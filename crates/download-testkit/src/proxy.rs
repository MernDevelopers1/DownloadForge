//! Proxy servers for tests (P7-4): a SOCKS5 proxy (optional user/password) and a plain HTTP
//! forward proxy. Both forward to the real target and record what they saw, so a test can prove
//! traffic went through the proxy, with which credentials and to which address.

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::oneshot;

#[derive(Default, Debug)]
pub struct ProxyStats {
    pub connections: AtomicUsize,
    pub auth_failures: AtomicUsize,
    /// SOCKS: CONNECT targets. HTTP: request lines (absolute-form).
    pub targets: Mutex<Vec<String>>,
    /// HTTP: `Proxy-Authorization` values seen.
    pub proxy_auth: Mutex<Vec<String>>,
    /// Custom host-to-address mapping for tests (P10-0).
    pub host_map: Mutex<HashMap<String, SocketAddr>>,
}

pub struct MockProxy {
    pub port: u16,
    pub stats: Arc<ProxyStats>,
    shutdown: Option<oneshot::Sender<()>>,
}

impl Drop for MockProxy {
    fn drop(&mut self) {
        if let Some(tx) = self.shutdown.take() {
            let _ = tx.send(());
        }
    }
}

async fn serve<F, Fut>(handler: F) -> MockProxy
where
    F: Fn(TcpStream, Arc<ProxyStats>) -> Fut + Send + Sync + 'static,
    Fut: std::future::Future<Output = std::io::Result<()>> + Send + 'static,
{
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind proxy");
    let port = listener.local_addr().unwrap().port();
    let stats = Arc::new(ProxyStats::default());
    let (tx, mut rx) = oneshot::channel::<()>();
    let s2 = Arc::clone(&stats);
    let handler = Arc::new(handler);
    tokio::spawn(async move {
        loop {
            tokio::select! {
                accepted = listener.accept() => {
                    let Ok((tcp, _)) = accepted else { continue };
                    s2.connections.fetch_add(1, Ordering::SeqCst);
                    let fut = handler(tcp, Arc::clone(&s2));
                    tokio::spawn(async move { let _ = fut.await; });
                }
                _ = &mut rx => break,
            }
        }
    });
    MockProxy {
        port,
        stats,
        shutdown: Some(tx),
    }
}

impl MockProxy {
    /// SOCKS5 proxy; with `login` it requires that user name and password (RFC 1929).
    pub async fn socks5(login: Option<(&str, &str)>) -> Self {
        let login = login.map(|(u, p)| (u.to_string(), p.to_string()));
        serve(move |tcp, stats| socks5_session(tcp, stats, login.clone())).await
    }

    /// HTTP forward proxy for `http://` targets (absolute-form requests); records the request
    /// line and `Proxy-Authorization`.
    pub async fn http() -> Self {
        serve(http_session).await
    }

    /// Maps a hostname to a specific upstream SocketAddr for testing name resolution.
    pub fn map_host(&self, host: &str, addr: SocketAddr) {
        self.stats
            .host_map
            .lock()
            .unwrap()
            .insert(host.to_string(), addr);
    }
}

async fn socks5_session(
    mut c: TcpStream,
    stats: Arc<ProxyStats>,
    login: Option<(String, String)>,
) -> std::io::Result<()> {
    let mut head = [0u8; 2];
    c.read_exact(&mut head).await?;
    let mut methods = vec![0u8; head[1] as usize];
    c.read_exact(&mut methods).await?;
    let want = if login.is_some() { 0x02 } else { 0x00 };
    if !methods.contains(&want) {
        c.write_all(&[0x05, 0xFF]).await?;
        return Ok(());
    }
    c.write_all(&[0x05, want]).await?;
    if let Some((user, pass)) = login {
        let mut v = [0u8; 2];
        c.read_exact(&mut v).await?;
        let mut u = vec![0u8; v[1] as usize];
        c.read_exact(&mut u).await?;
        let mut pl = [0u8; 1];
        c.read_exact(&mut pl).await?;
        let mut p = vec![0u8; pl[0] as usize];
        c.read_exact(&mut p).await?;
        if u != user.as_bytes() || p != pass.as_bytes() {
            stats.auth_failures.fetch_add(1, Ordering::SeqCst);
            c.write_all(&[0x01, 0x01]).await?;
            return Ok(());
        }
        c.write_all(&[0x01, 0x00]).await?;
    }
    let mut req = [0u8; 4];
    c.read_exact(&mut req).await?;
    let host: String = match req[3] {
        0x01 => {
            let mut a = [0u8; 4];
            c.read_exact(&mut a).await?;
            Ipv4Addr::from(a).to_string()
        }
        0x04 => {
            let mut a = [0u8; 16];
            c.read_exact(&mut a).await?;
            Ipv6Addr::from(a).to_string()
        }
        0x03 => {
            let mut l = [0u8; 1];
            c.read_exact(&mut l).await?;
            let mut n = vec![0u8; l[0] as usize];
            c.read_exact(&mut n).await?;
            String::from_utf8_lossy(&n).into_owned()
        }
        _ => return Ok(()),
    };
    let mut port = [0u8; 2];
    c.read_exact(&mut port).await?;
    let port = u16::from_be_bytes(port);
    stats.targets.lock().unwrap().push(format!("{host}:{port}"));
    let mapped = stats.host_map.lock().unwrap().get(&host).copied();
    let upstream = if let Some(addr) = mapped {
        TcpStream::connect(addr).await
    } else {
        match host.parse::<IpAddr>() {
            Ok(ip) => TcpStream::connect(SocketAddr::new(ip, port)).await,
            Err(_) => {
                TcpStream::connect(SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port)).await
            }
        }
    };
    let Ok(mut up) = upstream else {
        c.write_all(&[0x05, 0x05, 0x00, 0x01, 0, 0, 0, 0, 0, 0])
            .await?;
        return Ok(());
    };
    c.write_all(&[0x05, 0x00, 0x00, 0x01, 127, 0, 0, 1, 0, 0])
        .await?;
    let _ = tokio::io::copy_bidirectional(&mut c, &mut up).await;
    Ok(())
}

async fn http_session(c: TcpStream, stats: Arc<ProxyStats>) -> std::io::Result<()> {
    let mut reader = BufReader::new(c);
    let mut line = String::new();
    if reader.read_line(&mut line).await? == 0 {
        return Ok(());
    }
    let line = line.trim_end().to_string();

    let mut headers = Vec::new();
    loop {
        let mut h = String::new();
        reader.read_line(&mut h).await?;
        let h = h.trim_end().to_string();
        if h.is_empty() {
            break;
        }
        headers.push(h);
    }
    stats.targets.lock().unwrap().push(line.clone());
    for h in &headers {
        if let Some(v) = h
            .split_once(':')
            .filter(|(k, _)| k.eq_ignore_ascii_case("proxy-authorization"))
        {
            stats
                .proxy_auth
                .lock()
                .unwrap()
                .push(v.1.trim().to_string());
        }
    }
    // "GET http://host:port/path HTTP/1.1" -> connect to host:port, send origin-form.
    let mut parts = line.splitn(3, ' ');
    let (method, target, version) = (
        parts.next().unwrap_or(""),
        parts.next().unwrap_or(""),
        parts.next().unwrap_or("HTTP/1.1"),
    );
    let Some(rest) = target.strip_prefix("http://") else {
        reader
            .get_mut()
            .write_all(b"HTTP/1.1 501 Not Implemented\r\ncontent-length: 0\r\n\r\n")
            .await?;
        return Ok(());
    };
    let (authority, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
    let path = if path.is_empty() { "/" } else { path };
    let (host_part, port_str) = authority.split_once(':').unwrap_or((authority, "80"));
    let port: u16 = port_str.parse().unwrap_or(80);
    let mapped = {
        let map = stats.host_map.lock().unwrap();
        map.get(host_part)
            .copied()
            .or_else(|| map.get(authority).copied())
    };

    let mut up = if let Some(addr) = mapped {
        TcpStream::connect(addr).await?
    } else if let Ok(addr) = authority.parse::<SocketAddr>() {
        TcpStream::connect(addr).await?
    } else {
        TcpStream::connect(format!("127.0.0.1:{port}")).await?
    };
    let mut out = format!("{method} {path} {version}\r\n");
    for h in headers
        .iter()
        .filter(|h| !h.to_ascii_lowercase().starts_with("proxy-"))
    {
        out.push_str(h);
        out.push_str("\r\n");
    }
    out.push_str("connection: close\r\n\r\n");
    up.write_all(out.as_bytes()).await?;
    // One request per upstream connection: relay the response, then close the client side.
    let mut client = reader.into_inner();
    let _ = tokio::io::copy(&mut up, &mut client).await;
    let _ = client.shutdown().await;
    Ok(())
}
