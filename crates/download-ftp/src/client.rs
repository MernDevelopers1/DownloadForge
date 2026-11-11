//! In-house FTP/FTPS client on Tokio: just what downloading needs (RFC 959, 2228, 2389-free,
//! 2428 EPSV, 3659 SIZE/MDTM/REST, 4217 FTPS).
//!
//! Safety rules (A5.15):
//! - With `public_only`, every address the host resolves to must be public, and the client
//!   connects to the address it checked (no second lookup).
//! - Data connections always go to the control connection's peer address. A PASV reply names an
//!   address, but a hostile server could use it to make us connect into the LAN, so only its
//!   port is used.
//! - FTPS never falls back to plain text.

use std::io;
use std::net::IpAddr;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::Duration;

use rustls::pki_types::{CertificateDer, ServerName};
use rustls::{ClientConfig, RootCertStore};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader, ReadBuf};
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;
use url::Url;

use crate::FtpError;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Security {
    /// `ftp://`: plain text.
    None,
    /// `ftpes://`: plain greeting, then `AUTH TLS` (port 21).
    Explicit,
    /// `ftps://`: TLS from the first byte (port 990).
    Implicit,
}

/// Where to connect and as whom.
#[derive(Clone, Debug)]
pub struct Target {
    pub host: String,
    pub port: u16,
    /// Decoded remote path (`/dir/file.bin`).
    pub path: String,
    pub user: String,
    pub pass: String,
    pub security: Security,
}

impl Target {
    /// Parses an `ftp://`, `ftps://` or `ftpes://` URL. Credentials in the URL win over
    /// `site_login` (Site Manager); without either the login is anonymous.
    pub fn parse(url: &str, site_login: Option<(String, String)>) -> Result<Self, FtpError> {
        let u = Url::parse(url)?;
        let (security, default_port) = match u.scheme() {
            "ftp" => (Security::None, 21),
            "ftps" => (Security::Implicit, 990),
            "ftpes" => (Security::Explicit, 21),
            other => return Err(FtpError::Protocol(format!("not an FTP URL: {other}"))),
        };
        let host = u
            .host_str()
            .ok_or_else(|| FtpError::Protocol("missing host".into()))?
            .trim_start_matches('[')
            .trim_end_matches(']')
            .to_string();
        let path = percent_decode(u.path());
        if path.is_empty() || path.ends_with('/') {
            return Err(FtpError::Protocol(
                "the URL names a folder, not a file".into(),
            ));
        }
        if path.contains('\r') || path.contains('\n') {
            return Err(FtpError::Protocol("invalid characters in path".into()));
        }
        let (user, pass) = if !u.username().is_empty() && u.password().is_some() {
            (
                percent_decode(u.username()),
                percent_decode(u.password().unwrap_or("")),
            )
        } else if let Some((login_user, login_pass)) = site_login {
            let effective_user = if !u.username().is_empty() {
                percent_decode(u.username())
            } else {
                login_user
            };
            (effective_user, login_pass)
        } else if !u.username().is_empty() {
            (percent_decode(u.username()), "".into())
        } else {
            ("anonymous".into(), "downloadforge@".into())
        };
        if [&user, &pass]
            .iter()
            .any(|s| s.contains('\r') || s.contains('\n'))
        {
            return Err(FtpError::Protocol(
                "invalid characters in credentials".into(),
            ));
        }
        Ok(Self {
            host,
            port: u.port().unwrap_or(default_port),
            path,
            user,
            pass,
            security,
        })
    }

    pub fn file_name(&self) -> String {
        self.path.rsplit('/').next().unwrap_or("").to_string()
    }

    /// URL with any password stripped (safe to persist in database records and state files).
    pub fn sanitized_url(&self) -> String {
        let scheme = match self.security {
            Security::None => "ftp",
            Security::Explicit => "ftpes",
            Security::Implicit => "ftps",
        };
        let default_port = match self.security {
            Security::None | Security::Explicit => 21,
            Security::Implicit => 990,
        };
        // Always build on "ftp://placeholder" as ftp is a standard special scheme in WHATWG URL,
        // allowing set_host, set_port, set_username and set_path to work uniformly.
        let mut u = match Url::parse("ftp://placeholder") {
            Ok(url) => url,
            Err(_) => {
                return format!(
                    "{scheme}://{}/{}",
                    self.host,
                    self.path.trim_start_matches('/')
                )
            }
        };
        let host = if self.host.contains(':') && !self.host.starts_with('[') {
            format!("[{}]", self.host)
        } else {
            self.host.clone()
        };
        if u.set_host(Some(&host)).is_err() {
            // Handle set_host error (P10-0): fall back to manual formatting
            let user_part = if self.user != "anonymous" && !self.user.is_empty() {
                format!("{}@", self.user)
            } else {
                String::new()
            };
            let port_part = if self.port != default_port {
                format!(":{}", self.port)
            } else {
                String::new()
            };
            return format!(
                "{scheme}://{user_part}{host}{port_part}/{}",
                self.path.trim_start_matches('/')
            );
        }
        if self.port != default_port {
            let _ = u.set_port(Some(self.port));
        }
        if self.user != "anonymous" && !self.user.is_empty() {
            let _ = u.set_username(&self.user);
        }
        // Literal '%' in decoded path must be re-encoded as '%25' so it round-trips through re-parse.
        let clean_path = if self.path.starts_with('/') {
            self.path.replace('%', "%25")
        } else {
            format!("/{}", self.path.replace('%', "%25"))
        };
        u.set_path(&clean_path);
        let s = u.to_string();
        if scheme != "ftp" {
            s.replacen("ftp://", &format!("{scheme}://"), 1)
        } else {
            s
        }
    }
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

const MAX_REPLY_LINE: usize = 8 * 1024;

/// A TLS handshake bounded by the session timeout (a server that accepts TCP and then never
/// answers the ClientHello used to hang the job, and Pause with it).
async fn tls_connect(
    opts: &ClientOptions,
    name: ServerName<'static>,
    tcp: TcpStream,
) -> Result<tokio_rustls::client::TlsStream<TcpStream>, FtpError> {
    tokio::time::timeout(
        opts.timeout,
        TlsConnector::from(Arc::clone(&opts.tls)).connect(name, tcp),
    )
    .await
    .map_err(|_| {
        FtpError::Io(io::Error::new(
            io::ErrorKind::TimedOut,
            "TLS handshake timed out",
        ))
    })?
    .map_err(FtpError::Tls)
}

/// Connection policy shared by every session of a job.
#[derive(Clone)]
pub struct ClientOptions {
    pub public_only: bool,
    pub tls: Arc<ClientConfig>,
    pub timeout: Duration,
    /// Configured SOCKS5 proxy (P7-4); hosts on its bypass list connect directly.
    pub socks: Option<crate::socks::Socks5>,
}

impl ClientOptions {
    /// Public web PKI roots (webpki-roots), ring provider.
    pub fn new(public_only: bool) -> Self {
        let mut roots = RootCertStore::empty();
        roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        Self::with_roots(public_only, roots)
    }

    /// Trusts exactly `der` (tests use the testkit certificate).
    pub fn with_trusted_cert(public_only: bool, der: &[u8]) -> Self {
        let mut roots = RootCertStore::empty();
        roots
            .add(CertificateDer::from(der.to_vec()))
            .expect("valid test certificate");
        Self::with_roots(public_only, roots)
    }

    fn with_roots(public_only: bool, roots: RootCertStore) -> Self {
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let tls = ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .expect("ring supports the default TLS versions")
            .with_root_certificates(roots)
            .with_no_client_auth();
        Self {
            public_only,
            tls: Arc::new(tls),
            timeout: Duration::from_secs(30),
            socks: None,
        }
    }
}

/// A plain or TLS stream (control or data).
pub enum Stream {
    Plain(TcpStream),
    Tls(Box<tokio_rustls::client::TlsStream<TcpStream>>),
    /// Only while the control connection is being upgraded to TLS.
    Closed,
}

fn closed() -> io::Error {
    io::Error::new(io::ErrorKind::NotConnected, "stream is being upgraded")
}

impl AsyncRead for Stream {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        match self.get_mut() {
            Stream::Plain(s) => Pin::new(s).poll_read(cx, buf),
            Stream::Tls(s) => Pin::new(s.as_mut()).poll_read(cx, buf),
            Stream::Closed => Poll::Ready(Err(closed())),
        }
    }
}

impl AsyncWrite for Stream {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        match self.get_mut() {
            Stream::Plain(s) => Pin::new(s).poll_write(cx, buf),
            Stream::Tls(s) => Pin::new(s.as_mut()).poll_write(cx, buf),
            Stream::Closed => Poll::Ready(Err(closed())),
        }
    }
    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        match self.get_mut() {
            Stream::Plain(s) => Pin::new(s).poll_flush(cx),
            Stream::Tls(s) => Pin::new(s.as_mut()).poll_flush(cx),
            Stream::Closed => Poll::Ready(Err(closed())),
        }
    }
    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        match self.get_mut() {
            Stream::Plain(s) => Pin::new(s).poll_shutdown(cx),
            Stream::Tls(s) => Pin::new(s.as_mut()).poll_shutdown(cx),
            Stream::Closed => Poll::Ready(Ok(())),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Reply {
    pub code: u16,
    pub text: String,
}

impl Reply {
    fn class(&self) -> u16 {
        self.code / 100
    }
}

/// One logged-in control connection.
pub struct Session {
    ctrl: BufReader<Stream>,
    peer: IpAddr,
    opts: ClientOptions,
    server_name: ServerName<'static>,
    protect_data: bool,
    /// The SOCKS5 proxy this session tunnels through (data connections use it too).
    via: Option<crate::socks::Socks5>,
}

/// Resolves `host` and applies the public-only rule to every address.
async fn resolve(
    host: &str,
    port: u16,
    public_only: bool,
) -> Result<Vec<std::net::SocketAddr>, FtpError> {
    if public_only && (host.eq_ignore_ascii_case("localhost") || host.ends_with(".localhost")) {
        return Err(FtpError::PolicyBlocked(host.to_string()));
    }
    let addrs: Vec<_> = tokio::net::lookup_host((host, port)).await?.collect();
    if addrs.is_empty() {
        return Err(FtpError::Protocol(format!("{host} did not resolve")));
    }
    if public_only {
        if let Some(bad) = addrs
            .iter()
            .find(|a| !download_http::policy::is_public_ip(a.ip()))
        {
            return Err(FtpError::PolicyBlocked(format!("{host} ({})", bad.ip())));
        }
    }
    Ok(addrs)
}

impl Session {
    /// Connects, negotiates TLS as the URL asks, logs in and switches to binary mode.
    pub async fn open(target: &Target, opts: &ClientOptions) -> Result<Self, FtpError> {
        let addrs = resolve(&target.host, target.port, opts.public_only).await?;
        let via = opts.socks.clone().filter(|p| !p.bypasses(&target.host));
        let mut last_err = None;
        let mut tcp = None;
        for a in &addrs {
            let attempt = async {
                match &via {
                    // Tunnel to the checked address, never to a name the proxy would resolve.
                    Some(p) => p.connect(*a).await,
                    None => TcpStream::connect(a).await,
                }
            };
            match tokio::time::timeout(opts.timeout, attempt).await {
                Ok(Ok(s)) => {
                    tcp = Some((s, a.ip()));
                    break;
                }
                Ok(Err(e)) => last_err = Some(e),
                Err(_) => {
                    last_err = Some(io::Error::new(io::ErrorKind::TimedOut, "connect timed out"))
                }
            }
        }
        let (tcp, peer) = tcp.ok_or_else(|| FtpError::Io(last_err.unwrap()))?;
        let server_name = ServerName::try_from(target.host.clone())
            .map_err(|_| FtpError::Protocol(format!("invalid host name {}", target.host)))?;

        let stream = if target.security == Security::Implicit {
            Stream::Tls(Box::new(tls_connect(opts, server_name.clone(), tcp).await?))
        } else {
            Stream::Plain(tcp)
        };
        let mut s = Self {
            ctrl: BufReader::new(stream),
            peer,
            opts: opts.clone(),
            server_name,
            protect_data: target.security == Security::Implicit,
            via,
        };
        let greeting = s.read_reply().await?;
        if greeting.code == 421 {
            return Err(FtpError::TooManyConnections(greeting.text));
        }
        s.expect(greeting, &[2])?;

        if target.security == Security::Explicit {
            let r = s.command("AUTH TLS").await?;
            if r.code != 234 {
                // Never continue in plain text when the URL asked for TLS.
                return Err(FtpError::Protocol(format!(
                    "server refused TLS: {} {}",
                    r.code, r.text
                )));
            }
            // The server sends nothing until the handshake, so no buffered bytes are lost.
            let Stream::Plain(tcp) = std::mem::replace(s.ctrl.get_mut(), Stream::Closed) else {
                return Err(FtpError::Protocol(
                    "explicit TLS needs a plain connection".into(),
                ));
            };
            let tls = tls_connect(opts, s.server_name.clone(), tcp).await?;
            s.ctrl = BufReader::new(Stream::Tls(Box::new(tls)));
            s.protect_data = true;
        }

        let r = s.command(&format!("USER {}", target.user)).await?;
        let r = if r.code == 331 {
            s.command(&format!("PASS {}", target.pass)).await?
        } else {
            r
        };
        if r.code == 530 || r.class() != 2 {
            return Err(FtpError::AuthFailed);
        }
        if s.protect_data {
            let r = s.command("PBSZ 0").await?;
            s.expect(r, &[2])?;
            let r = s.command("PROT P").await?;
            s.expect(r, &[2])?;
        }
        let r = s.command("TYPE I").await?;
        s.expect(r, &[2])?;
        Ok(s)
    }

    fn expect(&self, r: Reply, classes: &[u16]) -> Result<Reply, FtpError> {
        if classes.contains(&r.class()) {
            Ok(r)
        } else if r.code == 421 {
            Err(FtpError::TooManyConnections(r.text))
        } else if r.code == 550 {
            Err(FtpError::NotFound(r.text))
        } else {
            Err(FtpError::Protocol(format!("{} {}", r.code, r.text)))
        }
    }

    async fn read_reply(&mut self) -> Result<Reply, FtpError> {
        let timeout = self.opts.timeout;
        tokio::time::timeout(timeout, self.read_reply_inner())
            .await
            .map_err(|_| {
                FtpError::Io(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "no reply from server",
                ))
            })?
    }

    /// One reply line, at most `MAX_REPLY_LINE` bytes (a server sending an endless line would
    /// otherwise grow memory for the whole reply timeout).
    async fn read_capped_line(&mut self, line: &mut String) -> Result<usize, FtpError> {
        let n = tokio::io::AsyncReadExt::take(&mut self.ctrl, MAX_REPLY_LINE as u64)
            .read_line(line)
            .await?;
        if n >= MAX_REPLY_LINE && !line.ends_with('\n') {
            return Err(FtpError::Protocol("reply line too long".into()));
        }
        Ok(n)
    }

    async fn read_reply_inner(&mut self) -> Result<Reply, FtpError> {
        let mut line = String::new();
        if self.read_capped_line(&mut line).await? == 0 {
            return Err(FtpError::Io(io::ErrorKind::UnexpectedEof.into()));
        }
        let code: u16 = line
            .get(..3)
            .and_then(|c| c.parse().ok())
            .ok_or_else(|| FtpError::Protocol(format!("bad reply: {}", line.trim_end())))?;
        let mut text = line.get(4..).unwrap_or("").trim_end().to_string();
        if line.as_bytes().get(3) == Some(&b'-') {
            // Multi-line reply: ends with "<code> ".
            let end = format!("{code} ");
            loop {
                line.clear();
                if self.read_capped_line(&mut line).await? == 0 {
                    return Err(FtpError::Io(io::ErrorKind::UnexpectedEof.into()));
                }
                if line.starts_with(&end) {
                    text = line[4..].trim_end().to_string();
                    break;
                }
            }
        }
        Ok(Reply { code, text })
    }

    async fn command(&mut self, cmd: &str) -> Result<Reply, FtpError> {
        let w = self.ctrl.get_mut();
        w.write_all(cmd.as_bytes()).await?;
        w.write_all(b"\r\n").await?;
        w.flush().await?;
        self.read_reply().await
    }

    pub async fn size(&mut self, path: &str) -> Result<Option<u64>, FtpError> {
        let r = self.command(&format!("SIZE {path}")).await?;
        match r.code {
            213 => Ok(r.text.trim().parse().ok()),
            550 => Err(FtpError::NotFound(r.text)),
            _ => Ok(None),
        }
    }

    pub async fn mdtm(&mut self, path: &str) -> Result<Option<String>, FtpError> {
        let r = self.command(&format!("MDTM {path}")).await?;
        Ok((r.code == 213).then(|| r.text.trim().to_string()))
    }

    /// Whether the server accepts `REST` (needed for resume and multiple connections).
    pub async fn supports_rest(&mut self) -> Result<bool, FtpError> {
        Ok(self.command("REST 0").await?.code == 350)
    }

    /// Opens a passive data connection to the control peer (never to the address in PASV).
    async fn open_data(&mut self) -> Result<TcpStream, FtpError> {
        let r = self.command("EPSV").await?;
        let port = if r.code == 229 {
            parse_epsv(&r.text)?
        } else {
            let r = self.command("PASV").await?;
            if r.code != 227 {
                return Err(FtpError::Protocol(format!(
                    "passive mode refused: {} {}",
                    r.code, r.text
                )));
            }
            parse_pasv_port(&r.text)?
        };
        let addr = std::net::SocketAddr::new(self.peer, port);
        let connect = async {
            match &self.via {
                Some(p) => p.connect(addr).await,
                None => TcpStream::connect(addr).await,
            }
        };
        tokio::time::timeout(self.opts.timeout, connect)
            .await
            .map_err(|_| {
                FtpError::Io(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "data connection timed out",
                ))
            })?
            .map_err(FtpError::Io)
    }

    /// Starts a download of `path` from `offset`. Read the returned stream to EOF, then call
    /// [`Session::finish`]; or drop both to abort (used when a segment has all its bytes).
    pub async fn retr(&mut self, path: &str, offset: u64) -> Result<Stream, FtpError> {
        let tcp = self.open_data().await?;
        if offset > 0 {
            let r = self.command(&format!("REST {offset}")).await?;
            if r.code != 350 {
                return Err(FtpError::Protocol(format!(
                    "resume refused: {} {}",
                    r.code, r.text
                )));
            }
        }
        let r = self.command(&format!("RETR {path}")).await?;
        self.expect(r, &[1])?;
        if self.protect_data {
            let tls = tls_connect(&self.opts, self.server_name.clone(), tcp).await?;
            Ok(Stream::Tls(Box::new(tls)))
        } else {
            Ok(Stream::Plain(tcp))
        }
    }

    /// Reads the end-of-transfer reply after the data stream reached EOF.
    pub async fn finish(&mut self) -> Result<(), FtpError> {
        let r = self.read_reply().await?;
        self.expect(r, &[2]).map(|_| ())
    }

    pub async fn quit(mut self) {
        let _ = tokio::time::timeout(Duration::from_secs(2), self.command("QUIT")).await;
    }
}

fn parse_epsv(text: &str) -> Result<u16, FtpError> {
    // "Entering Extended Passive Mode (|||6446|)"
    let inner = text
        .split('(')
        .nth(1)
        .and_then(|s| s.split(')').next())
        .ok_or_else(|| FtpError::Protocol(format!("bad EPSV reply: {text}")))?;
    let delim = inner.chars().next().unwrap_or('|');
    inner
        .split(delim)
        .nth(3)
        .and_then(|p| p.parse().ok())
        .ok_or_else(|| FtpError::Protocol(format!("bad EPSV reply: {text}")))
}

fn parse_pasv_port(text: &str) -> Result<u16, FtpError> {
    // "Entering Passive Mode (h1,h2,h3,h4,p1,p2)": the address part is deliberately ignored.
    let nums: Vec<u16> = text
        .chars()
        .skip_while(|c| !c.is_ascii_digit())
        .collect::<String>()
        .split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .filter_map(|s| s.parse().ok())
        .collect();
    if nums.len() < 6 || nums[4] > 255 || nums[5] > 255 {
        return Err(FtpError::Protocol(format!("bad PASV reply: {text}")));
    }
    Ok(nums[4] * 256 + nums[5])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_urls_credentials_and_schemes() {
        let t = Target::parse("ftp://host.example/pub/a%20b.iso", None).unwrap();
        assert_eq!(
            (t.port, t.path.as_str(), t.user.as_str()),
            (21, "/pub/a b.iso", "anonymous")
        );
        assert_eq!(t.security, Security::None);
        let t = Target::parse(
            "ftps://u%40x:p%3Aw@host.example/f.bin",
            Some(("site".into(), "x".into())),
        )
        .unwrap();
        assert_eq!(
            (t.port, t.user.as_str(), t.pass.as_str()),
            (990, "u@x", "p:w")
        );
        assert_eq!(t.security, Security::Implicit);
        let t = Target::parse(
            "ftpes://host.example:2121/f.bin",
            Some(("site".into(), "pw".into())),
        )
        .unwrap();
        assert_eq!(
            (t.port, t.user.as_str(), t.security),
            (2121, "site", Security::Explicit)
        );
        assert!(Target::parse("ftp://host.example/dir/", None).is_err());
        assert!(Target::parse("http://host.example/f", None).is_err());
        assert!(Target::parse("ftp://host.example/a%0D%0ADELE%20x", None).is_err());
    }

    #[test]
    fn passive_replies_yield_only_a_port() {
        assert_eq!(
            parse_epsv("Entering Extended Passive Mode (|||6446|)").unwrap(),
            6446
        );
        assert_eq!(
            parse_pasv_port("Entering Passive Mode (10,0,0,7,25,10).").unwrap(),
            25 * 256 + 10
        );
        assert!(parse_pasv_port("Entering Passive Mode (1,2,3)").is_err());
    }
}
