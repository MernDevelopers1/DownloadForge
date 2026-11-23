//! A small FTP/FTPS server for tests (P7-3). It serves files from memory and supports what the
//! DownloadForge client uses: USER/PASS, TYPE I, SIZE, MDTM, EPSV, PASV, REST, RETR, QUIT, and
//! FTPS both explicit (`AUTH TLS`, `PBSZ`, `PROT P`) and implicit (TLS from the first byte).
//!
//! Faults are explicit so tests can prove behaviour instead of hoping for it: a PASV reply that
//! advertises another address, a slow sender for pause/restart tests, and counters for REST
//! offsets and concurrent data connections.

use std::collections::HashMap;
use std::io;
use std::net::{Ipv4Addr, SocketAddr};
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use std::time::Duration;

use tokio::io::{
    AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader, ReadBuf,
};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::oneshot;
use tokio_rustls::rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use tokio_rustls::rustls::ServerConfig;
use tokio_rustls::TlsAcceptor;

/// The test CA that signed the server certificate (CN=localhost, SAN localhost + 127.0.0.1).
/// Trust it in the client.
pub const TEST_CERT_DER: &[u8] = include_bytes!("../fixtures/tls/ca.der");
const SERVER_CERT_DER: &[u8] = include_bytes!("../fixtures/tls/cert.der");
const TEST_KEY_DER: &[u8] = include_bytes!("../fixtures/tls/key.der");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FtpTls {
    None,
    /// Plain greeting, then `AUTH TLS` upgrades the control connection.
    Explicit,
    /// TLS from the first byte on both control and data connections.
    Implicit,
}

#[derive(Clone, Debug)]
pub struct FtpMockOptions {
    pub files: HashMap<String, Vec<u8>>,
    pub user: String,
    pub pass: String,
    pub tls: FtpTls,
    /// Address advertised in PASV replies (default 127.0.0.1). A test sets another address to
    /// prove the client never follows it.
    pub pasv_advertise: Ipv4Addr,
    /// Disable EPSV so the client must fall back to PASV.
    pub epsv: bool,
    /// Bytes sent per write on data connections, with `chunk_delay` between writes.
    pub chunk: usize,
    pub chunk_delay: Duration,
    /// Value for MDTM (`YYYYMMDDHHMMSS`), or None for "550 not supported".
    pub mdtm: Option<String>,
    /// Limit concurrent connections per IP. Excess connections receive `421 Too many connections`.
    pub max_connections_per_ip: usize,
    /// Require TLS session resumption on data channels (mimics vsftpd require_ssl_reuse=YES).
    pub require_ssl_reuse: bool,
    /// When true (default), if control connection closes while transferring, abort data transfer
    /// immediately so server active connection count drops without lag (P10-0).
    pub close_on_control_eof: bool,
}

impl Default for FtpMockOptions {
    fn default() -> Self {
        Self {
            files: HashMap::new(),
            user: "user".into(),
            pass: "pass".into(),
            tls: FtpTls::None,
            pasv_advertise: Ipv4Addr::LOCALHOST,
            epsv: true,
            chunk: 64 * 1024,
            chunk_delay: Duration::ZERO,
            mdtm: Some("20261106120000".into()),
            max_connections_per_ip: 0,
            require_ssl_reuse: false,
            close_on_control_eof: true,
        }
    }
}

#[derive(Default, Debug)]
pub struct FtpStats {
    pub logins: AtomicUsize,
    pub retr: AtomicUsize,
    pub active_control: AtomicUsize,
    pub active_data: AtomicUsize,
    pub max_active_data: AtomicUsize,
    pub rest_offsets: Mutex<Vec<u64>>,
    pub tls_data_connections: AtomicUsize,
    pub rejected_421: AtomicUsize,
}

pub struct MockFtpServer {
    pub port: u16,
    pub stats: Arc<FtpStats>,
    files: Arc<Mutex<HashMap<String, Vec<u8>>>>,
    mdtm: Arc<Mutex<Option<String>>>,
    shutdown: Option<oneshot::Sender<()>>,
}

impl MockFtpServer {
    pub async fn start(opts: FtpMockOptions) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind ftp mock");
        let port = listener.local_addr().unwrap().port();
        let stats = Arc::new(FtpStats::default());
        let files = Arc::new(Mutex::new(opts.files.clone()));
        let mdtm = Arc::new(Mutex::new(opts.mdtm.clone()));
        let acceptor = TlsAcceptor::from(Arc::new(server_config()));
        let (tx, mut rx) = oneshot::channel::<()>();
        let (s2, f2, m2) = (Arc::clone(&stats), Arc::clone(&files), Arc::clone(&mdtm));
        tokio::spawn(async move {
            loop {
                tokio::select! {
                    accepted = listener.accept() => {
                        let Ok((tcp, _)) = accepted else { continue };
                        let session = Session {
                            opts: opts.clone(),
                            stats: Arc::clone(&s2),
                            files: Arc::clone(&f2),
                            mdtm: Arc::clone(&m2),
                            acceptor: acceptor.clone(),
                        };
                        tokio::spawn(async move { let _ = session.run(tcp).await; });
                    }
                    _ = &mut rx => break,
                }
            }
        });
        Self {
            port,
            stats,
            files,
            mdtm,
            shutdown: Some(tx),
        }
    }

    /// Replaces a file's content (and MDTM) on the server: "the file changed".
    pub fn replace_file(&self, path: &str, content: Vec<u8>, mdtm: Option<&str>) {
        self.files.lock().unwrap().insert(path.to_string(), content);
        *self.mdtm.lock().unwrap() = mdtm.map(str::to_string);
    }
}

impl Drop for MockFtpServer {
    fn drop(&mut self) {
        if let Some(tx) = self.shutdown.take() {
            let _ = tx.send(());
        }
    }
}

fn server_config() -> ServerConfig {
    let cert = CertificateDer::from(SERVER_CERT_DER.to_vec());
    let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(TEST_KEY_DER.to_vec()));
    let provider = Arc::new(tokio_rustls::rustls::crypto::ring::default_provider());
    ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .expect("tls versions")
        .with_no_client_auth()
        .with_single_cert(vec![cert], key)
        .expect("test cert")
}

/// Control or data stream, plain or TLS.
enum Conn {
    Plain(TcpStream),
    Tls(Box<tokio_rustls::server::TlsStream<TcpStream>>),
}

impl AsyncRead for Conn {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        match self.get_mut() {
            Conn::Plain(s) => Pin::new(s).poll_read(cx, buf),
            Conn::Tls(s) => Pin::new(s.as_mut()).poll_read(cx, buf),
        }
    }
}

impl AsyncWrite for Conn {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        match self.get_mut() {
            Conn::Plain(s) => Pin::new(s).poll_write(cx, buf),
            Conn::Tls(s) => Pin::new(s.as_mut()).poll_write(cx, buf),
        }
    }
    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        match self.get_mut() {
            Conn::Plain(s) => Pin::new(s).poll_flush(cx),
            Conn::Tls(s) => Pin::new(s.as_mut()).poll_flush(cx),
        }
    }
    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        match self.get_mut() {
            Conn::Plain(s) => Pin::new(s).poll_shutdown(cx),
            Conn::Tls(s) => Pin::new(s.as_mut()).poll_shutdown(cx),
        }
    }
}

struct ActiveGuard(Arc<FtpStats>);

impl Drop for ActiveGuard {
    fn drop(&mut self) {
        self.0.active_control.fetch_sub(1, Ordering::SeqCst);
    }
}

struct Session {
    opts: FtpMockOptions,
    stats: Arc<FtpStats>,
    files: Arc<Mutex<HashMap<String, Vec<u8>>>>,
    mdtm: Arc<Mutex<Option<String>>>,
    acceptor: TlsAcceptor,
}

impl Session {
    async fn run(self, tcp: TcpStream) -> io::Result<()> {
        let conn = if self.opts.tls == FtpTls::Implicit {
            Conn::Tls(Box::new(self.acceptor.accept(tcp).await?))
        } else {
            Conn::Plain(tcp)
        };
        let mut ctrl = BufReader::new(conn);
        let mut active = self.stats.active_control.fetch_add(1, Ordering::SeqCst) + 1;
        let _guard = ActiveGuard(Arc::clone(&self.stats));
        let limit = self.opts.max_connections_per_ip;
        // A session counts until its own task has seen the client's close, so a client that
        // closes a connection and opens the next one at once can be counted twice for ~1 ms
        // and get a 421 that depends on scheduling (flaky `ftp_421_*` tests on CI). Give
        // closes already in flight a moment to land; a real excess connection is still refused.
        let grace = tokio::time::Instant::now() + std::time::Duration::from_millis(250);
        while limit > 0 && active > limit && tokio::time::Instant::now() < grace {
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
            active = self.stats.active_control.load(Ordering::SeqCst);
        }
        if limit > 0 && active > limit {
            self.stats.rejected_421.fetch_add(1, Ordering::SeqCst);
            let _ = reply(&mut ctrl, "421 Too many connections from this IP.").await;
            return Ok(());
        }

        reply(&mut ctrl, "220 DownloadForge test FTP").await?;
        let mut user_ok = false;
        let mut logged_in = false;
        let mut protect_data = self.opts.tls == FtpTls::Implicit;
        let mut rest: u64 = 0;
        let mut data_listener: Option<TcpListener> = None;
        let mut line = String::new();
        loop {
            line.clear();
            if ctrl.read_line(&mut line).await? == 0 {
                break;
            }
            let trimmed = line.trim_end();
            let (cmd, arg) = match trimmed.split_once(' ') {
                Some((c, a)) => (c.to_ascii_uppercase(), a.to_string()),
                None => (trimmed.to_ascii_uppercase(), String::new()),
            };
            match cmd.as_str() {
                "AUTH" if self.opts.tls == FtpTls::Explicit && arg.eq_ignore_ascii_case("TLS") => {
                    reply(&mut ctrl, "234 Proceed with negotiation.").await?;
                    let Conn::Plain(tcp) = ctrl.into_inner() else {
                        break;
                    };
                    ctrl = BufReader::new(Conn::Tls(Box::new(self.acceptor.accept(tcp).await?)));
                }
                "AUTH" => reply(&mut ctrl, "502 TLS not available.").await?,
                "PBSZ" => reply(&mut ctrl, "200 PBSZ=0").await?,
                "PROT" => {
                    protect_data = arg.eq_ignore_ascii_case("P");
                    reply(&mut ctrl, "200 Protection level set.").await?;
                }
                "USER" => {
                    user_ok = arg == self.opts.user;
                    reply(&mut ctrl, "331 Password required.").await?;
                }
                "PASS" => {
                    if user_ok && arg == self.opts.pass {
                        logged_in = true;
                        self.stats.logins.fetch_add(1, Ordering::SeqCst);
                        reply(&mut ctrl, "230 Logged in.").await?;
                    } else {
                        reply(&mut ctrl, "530 Login incorrect.").await?;
                    }
                }
                "QUIT" => {
                    reply(&mut ctrl, "221 Bye.").await?;
                    break;
                }
                _ if !logged_in => reply(&mut ctrl, "530 Please login.").await?,
                "TYPE" => reply(&mut ctrl, "200 Type set.").await?,
                "SIZE" => match self.file(&arg) {
                    Some(f) => reply(&mut ctrl, &format!("213 {}", f.len())).await?,
                    None => reply(&mut ctrl, "550 No such file.").await?,
                },
                "MDTM" => {
                    let m = self.mdtm.lock().unwrap().clone();
                    match (self.file(&arg), m) {
                        (Some(_), Some(m)) => reply(&mut ctrl, &format!("213 {m}")).await?,
                        _ => reply(&mut ctrl, "550 Not available.").await?,
                    }
                }
                "EPSV" if self.opts.epsv => {
                    let l = TcpListener::bind("127.0.0.1:0").await?;
                    let p = l.local_addr()?.port();
                    data_listener = Some(l);
                    reply(
                        &mut ctrl,
                        &format!("229 Entering Extended Passive Mode (|||{p}|)"),
                    )
                    .await?;
                }
                "PASV" => {
                    let l = TcpListener::bind("127.0.0.1:0").await?;
                    let p = l.local_addr()?.port();
                    data_listener = Some(l);
                    let o = self.opts.pasv_advertise.octets();
                    reply(
                        &mut ctrl,
                        &format!(
                            "227 Entering Passive Mode ({},{},{},{},{},{}).",
                            o[0],
                            o[1],
                            o[2],
                            o[3],
                            p / 256,
                            p % 256
                        ),
                    )
                    .await?;
                }
                "REST" => match arg.parse::<u64>() {
                    Ok(off) => {
                        rest = off;
                        self.stats.rest_offsets.lock().unwrap().push(off);
                        reply(&mut ctrl, &format!("350 Restarting at {off}.")).await?;
                    }
                    Err(_) => reply(&mut ctrl, "501 Bad offset.").await?,
                },
                "RETR" => {
                    let Some(content) = self.file(&arg) else {
                        reply(&mut ctrl, "550 No such file.").await?;
                        continue;
                    };
                    let Some(listener) = data_listener.take() else {
                        reply(&mut ctrl, "425 Use EPSV or PASV first.").await?;
                        continue;
                    };
                    let offset = std::mem::take(&mut rest) as usize;
                    reply(&mut ctrl, "150 Opening BINARY mode data connection.").await?;
                    self.stats.retr.fetch_add(1, Ordering::SeqCst);
                    let sent = if self.opts.close_on_control_eof {
                        let data_fut = self.send_data(
                            listener,
                            &content[offset.min(content.len())..],
                            protect_data,
                        );
                        let mut eof_b = [0u8; 1];
                        tokio::select! {
                            res = data_fut => res,
                            read_res = ctrl.read(&mut eof_b) => {
                                match read_res {
                                    Ok(0) => Err(io::Error::new(io::ErrorKind::ConnectionReset, "control EOF")),
                                    Ok(_) => Err(io::Error::new(io::ErrorKind::Interrupted, "control command during transfer")),
                                    Err(e) => Err(e),
                                }
                            }
                        }
                    } else {
                        self.send_data(
                            listener,
                            &content[offset.min(content.len())..],
                            protect_data,
                        )
                        .await
                    };
                    match sent {
                        Ok(()) => reply(&mut ctrl, "226 Transfer complete.").await?,
                        Err(_) => {
                            let _ =
                                reply(&mut ctrl, "426 Connection closed; transfer aborted.").await;
                            break;
                        }
                    }
                }
                _ => reply(&mut ctrl, "502 Command not implemented.").await?,
            }
        }
        Ok(())
    }

    fn file(&self, path: &str) -> Option<Vec<u8>> {
        let key = if path.starts_with('/') {
            path.to_string()
        } else {
            format!("/{path}")
        };
        self.files.lock().unwrap().get(&key).cloned()
    }

    async fn send_data(&self, listener: TcpListener, bytes: &[u8], tls: bool) -> io::Result<()> {
        let (tcp, _) = tokio::time::timeout(Duration::from_secs(10), listener.accept())
            .await
            .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "no data connection"))??;
        let mut data = if tls {
            self.stats
                .tls_data_connections
                .fetch_add(1, Ordering::SeqCst);
            let tls_stream = self.acceptor.accept(tcp).await?;
            if self.opts.require_ssl_reuse {
                let (_, conn) = tls_stream.get_ref();
                if conn.handshake_kind() != Some(tokio_rustls::rustls::HandshakeKind::Resumed) {
                    return Err(io::Error::new(
                        io::ErrorKind::PermissionDenied,
                        "522 SSL connection failed; session reuse required",
                    ));
                }
            }
            Conn::Tls(Box::new(tls_stream))
        } else {
            Conn::Plain(tcp)
        };
        let now = self.stats.active_data.fetch_add(1, Ordering::SeqCst) + 1;
        self.stats.max_active_data.fetch_max(now, Ordering::SeqCst);
        let result = async {
            for chunk in bytes.chunks(self.opts.chunk.max(1)) {
                data.write_all(chunk).await?;
                if !self.opts.chunk_delay.is_zero() {
                    tokio::time::sleep(self.opts.chunk_delay).await;
                }
            }
            data.shutdown().await
        }
        .await;
        self.stats.active_data.fetch_sub(1, Ordering::SeqCst);
        result
    }
}

async fn reply(ctrl: &mut BufReader<Conn>, text: &str) -> io::Result<()> {
    let w = ctrl.get_mut();
    w.write_all(format!("{text}\r\n").as_bytes()).await?;
    w.flush().await
}

/// Address of the mock for building URLs.
pub fn local(port: u16) -> SocketAddr {
    SocketAddr::from((Ipv4Addr::LOCALHOST, port))
}
