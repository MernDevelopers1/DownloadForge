//! Minimal SOCKS5 client (RFC 1928, user/password RFC 1929) for FTP through the configured
//! proxy (P7-4). It always connects by IP: the target was resolved and checked against the
//! public-only rule first, so the proxy cannot be used to reach a different address.

use std::io;
use std::net::{IpAddr, SocketAddr};

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

#[derive(Clone, PartialEq, Eq)]
pub struct Socks5 {
    pub host: String,
    pub port: u16,
    pub username: Option<String>,
    pub password: Option<String>,
    /// Hosts that connect directly (same syntax as the HTTP bypass list: exact host,
    /// `*.example.com` / `.example.com`, IP, or `*`).
    pub bypass: String,
}

impl std::fmt::Debug for Socks5 {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Socks5")
            .field("host", &self.host)
            .field("port", &self.port)
            .field("username", &self.username)
            .field("password", &self.password.as_ref().map(|_| "<set>"))
            .finish()
    }
}

impl Socks5 {
    /// Whether `host` is on the bypass list.
    pub fn bypasses(&self, host: &str) -> bool {
        let host = host.trim_end_matches('.').to_ascii_lowercase();
        self.bypass
            .split(|c: char| c == ',' || c.is_whitespace())
            .map(|t| t.trim().trim_end_matches('.').to_ascii_lowercase())
            .filter(|t| !t.is_empty())
            .any(|t| {
                if t == "*" {
                    return true;
                }
                let suffix = t.strip_prefix("*.").or_else(|| t.strip_prefix('.'));
                match suffix {
                    Some(s) => host == s || host.ends_with(&format!(".{s}")),
                    None => host == t,
                }
            })
    }

    /// Opens a tunnel to `target` through the proxy.
    pub async fn connect(&self, target: SocketAddr) -> io::Result<TcpStream> {
        let mut s = TcpStream::connect((self.host.as_str(), self.port)).await?;
        let with_login = self.username.is_some();
        let methods: &[u8] = if with_login { &[0x00, 0x02] } else { &[0x00] };
        let mut hello = vec![0x05, methods.len() as u8];
        hello.extend_from_slice(methods);
        s.write_all(&hello).await?;
        let mut choice = [0u8; 2];
        s.read_exact(&mut choice).await?;
        if choice[0] != 0x05 {
            return Err(bad("not a SOCKS5 proxy"));
        }
        match choice[1] {
            0x00 => {}
            0x02 if with_login => {
                let user = self.username.as_deref().unwrap_or("").as_bytes();
                let pass = self.password.as_deref().unwrap_or("").as_bytes();
                if user.len() > 255 || pass.len() > 255 {
                    return Err(bad("proxy user name or password too long"));
                }
                let mut auth = vec![0x01, user.len() as u8];
                auth.extend_from_slice(user);
                auth.push(pass.len() as u8);
                auth.extend_from_slice(pass);
                s.write_all(&auth).await?;
                let mut status = [0u8; 2];
                s.read_exact(&mut status).await?;
                if status[1] != 0x00 {
                    return Err(io::Error::new(
                        io::ErrorKind::PermissionDenied,
                        "the SOCKS5 proxy rejected the user name or password",
                    ));
                }
            }
            _ => return Err(bad("the SOCKS5 proxy accepts no offered login method")),
        }
        let mut req = vec![0x05, 0x01, 0x00];
        match target.ip() {
            IpAddr::V4(v4) => {
                req.push(0x01);
                req.extend_from_slice(&v4.octets());
            }
            IpAddr::V6(v6) => {
                req.push(0x04);
                req.extend_from_slice(&v6.octets());
            }
        }
        req.extend_from_slice(&target.port().to_be_bytes());
        s.write_all(&req).await?;
        let mut head = [0u8; 4];
        s.read_exact(&mut head).await?;
        if head[1] != 0x00 {
            return Err(io::Error::new(
                io::ErrorKind::ConnectionRefused,
                format!("the SOCKS5 proxy could not connect (reply {})", head[1]),
            ));
        }
        let skip = match head[3] {
            0x01 => 4,
            0x04 => 16,
            0x03 => {
                let mut len = [0u8; 1];
                s.read_exact(&mut len).await?;
                len[0] as usize
            }
            _ => return Err(bad("bad SOCKS5 reply")),
        } + 2;
        let mut rest = vec![0u8; skip];
        s.read_exact(&mut rest).await?;
        Ok(s)
    }
}

fn bad(msg: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bypass_list_matches_hosts_and_subdomains_only() {
        let p = Socks5 {
            host: "proxy".into(),
            port: 1080,
            username: None,
            password: None,
            bypass: "files.lan, *.corp.example .intra 10.0.0.5".into(),
        };
        assert!(p.bypasses("files.lan"));
        assert!(p.bypasses("a.corp.example") && p.bypasses("corp.example"));
        assert!(p.bypasses("x.intra") && p.bypasses("10.0.0.5"));
        assert!(!p.bypasses("evilcorp.example") && !p.bypasses("files.lan.example"));
    }
}
