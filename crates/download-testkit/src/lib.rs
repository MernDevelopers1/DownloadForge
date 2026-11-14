//! DownloadForge Testkit: a fault-injecting mock HTTP/1.1 server for engine integration tests.
//!
//! Each `Faults` flag reproduces a real-world server behaviour that a download manager must
//! survive without corrupting data (see DOCS/DownloadForge_Master_Implementation_Plan.md, P0-T1).

pub mod auth;
pub mod ftp;
pub mod proxy;

use sha2_10::{Digest, Sha256};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

/// Server misbehaviours that can be combined freely.
#[derive(Debug, Clone, Default)]
pub struct Faults {
    /// Always answer `200 OK` with the full body, ignoring `Range`.
    pub ignore_range: bool,
    /// Answer HEAD with this status (e.g. 405) instead of 200.
    pub head_status: Option<u16>,
    /// Answer HEAD with `200` and `Content-Length: 0` although GET sends the body (YouTube
    /// watch pages do this).
    pub head_zero_length: bool,
    /// Delay applied after every 64 KiB written for ranges whose start is in `[from, to)`.
    pub slow_range: Option<(u64, u64, Duration)>,
    /// Delay applied after every 64 KiB for every response.
    pub throttle_per_64k: Option<Duration>,
    /// Close the connection after writing this many body bytes, for the first `drop_count` GETs.
    pub drop_after_bytes: Option<u64>,
    pub drop_count: usize,
    /// Answer the first `n` GETs with `status` and `Retry-After: secs`.
    pub transient: Option<(u16, u64, usize)>,
    /// Answer every GET with this permanent status.
    pub fail_status: Option<u16>,
    /// After `n` GETs, the ETag changes and the body becomes `alt_body`.
    pub change_after: Option<usize>,
    pub alt_body: Option<Arc<Vec<u8>>>,
    /// Keep the TCP connection open after each response (HTTP keep-alive).
    pub keep_alive: bool,
    /// Advertise `Content-Encoding: gzip` (body is still identity) to test rejection.
    pub fake_gzip: bool,
    /// Send `Content-Disposition` with this raw header value.
    pub content_disposition: Option<String>,
    /// Send `Content-Type` with this raw header value.
    pub content_type: Option<String>,
    /// After `n` requests, return 403 Forbidden (simulating link expiry).
    pub expire_after: Option<usize>,
    /// Redirect the first request of every path through this many 302 hops.
    pub redirect_hops: u32,
    /// If set, redirect requests to this target URL.
    pub redirect_to: Option<String>,
    /// Omit `Accept-Ranges` and `ETag` (server with no range support advertised).
    pub no_range_headers: bool,
    /// Omit `Content-Length` on 200 responses (length unknown; body ends when the socket closes).
    pub no_content_length: bool,
    /// For the first `drop_count` GETs: write this many body bytes, then hold the socket open
    /// silently for the given duration (a stalled connection, not a clean close).
    pub stall_after_bytes: Option<(u64, Duration)>,
    /// Require this login on every request (P7-5); 401 with the scheme's challenge otherwise.
    /// NTLM authenticates the connection (keep-alive is forced for its handshake).
    pub require_auth: Option<auth::RequireAuth>,
    /// Corrupt a single byte at this absolute body offset by replacing it with this byte value.
    pub corrupt_byte_at: Option<(u64, u8)>,
    /// Answer 403 to every request that lacks this exact header (name, value), like a CDN that
    /// needs the extractor's headers.
    pub require_header: Option<(String, String)>,
}

/// Observations recorded by the server, for assertions.
#[derive(Debug, Default)]
pub struct Stats {
    pub requests: AtomicUsize,
    pub gets: AtomicUsize,
    pub heads: AtomicUsize,
    pub body_bytes: AtomicU64,
    pub ranges: Mutex<Vec<String>>,
    pub active_connections: AtomicUsize,
    pub peak_connections: AtomicUsize,
    /// 401 answers sent.
    pub auth_challenges: AtomicUsize,
    /// Requests carrying an `Authorization` header.
    pub authorized_requests: AtomicUsize,
}

struct ConnGuard(Arc<Stats>);
impl Drop for ConnGuard {
    fn drop(&mut self) {
        self.0.active_connections.fetch_sub(1, Ordering::SeqCst);
    }
}

pub struct MockServer {
    pub url: String,
    pub base: String,
    pub stats: Arc<Stats>,
    handle: tokio::task::JoinHandle<()>,
}

impl Drop for MockServer {
    fn drop(&mut self) {
        self.handle.abort();
    }
}

/// Deterministic pseudo-random fixture of `len` bytes.
pub fn fixture(len: usize) -> Vec<u8> {
    let mut x: u64 = 0x9E37_79B9_7F4A_7C15 ^ len as u64;
    (0..len)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x >> 24) as u8
        })
        .collect()
}

pub fn sha256_hex(data: &[u8]) -> String {
    Sha256::digest(data)
        .iter()
        .map(|b| format!("{:02x}", b))
        .collect()
}

impl MockServer {
    pub async fn start(body: Vec<u8>, faults: Faults) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind mock server");
        let base = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
        let url = format!("{}/files/fixture.bin", base);
        let stats = Arc::new(Stats::default());
        let ctx = Arc::new(Ctx {
            body: Arc::new(body),
            faults,
            stats: Arc::clone(&stats),
        });
        let handle = tokio::spawn(async move {
            while let Ok((sock, _)) = listener.accept().await {
                let c = Arc::clone(&ctx);
                tokio::spawn(async move {
                    let cur = c.stats.active_connections.fetch_add(1, Ordering::SeqCst) + 1;
                    c.stats.peak_connections.fetch_max(cur, Ordering::SeqCst);
                    let _guard = ConnGuard(Arc::clone(&c.stats));
                    let _ = serve_conn(sock, c).await;
                });
            }
        });
        Self {
            url,
            base,
            stats,
            handle,
        }
    }
}

struct Ctx {
    body: Arc<Vec<u8>>,
    faults: Faults,
    stats: Arc<Stats>,
}

struct Request {
    method: String,
    path: String,
    range: Option<String>,
    if_range: Option<String>,
    authorization: Option<String>,
    headers: Vec<(String, String)>,
    connection_close: bool,
}

async fn read_request(sock: &mut TcpStream) -> std::io::Result<Option<Request>> {
    let mut buf = Vec::with_capacity(2048);
    let mut tmp = [0u8; 1024];
    loop {
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            let head = String::from_utf8_lossy(&buf[..pos]).to_string();
            let mut lines = head.lines();
            let first = lines.next().unwrap_or_default();
            let mut parts = first.split_whitespace();
            let method = parts.next().unwrap_or_default().to_string();
            let path = parts.next().unwrap_or("/").to_string();
            let mut range = None;
            let mut if_range = None;
            let mut authorization = None;
            let mut connection_close = false;
            let mut headers = Vec::new();
            for l in lines {
                if let Some((k, v)) = l.split_once(':') {
                    headers.push((k.trim().to_ascii_lowercase(), v.trim().to_string()));
                    match k.trim().to_ascii_lowercase().as_str() {
                        "range" => range = Some(v.trim().to_string()),
                        "if-range" => if_range = Some(v.trim().to_string()),
                        "authorization" => authorization = Some(v.trim().to_string()),
                        "connection" => connection_close = v.trim().eq_ignore_ascii_case("close"),
                        _ => {}
                    }
                }
            }
            return Ok(Some(Request {
                method,
                path,
                range,
                if_range,
                authorization,
                headers,
                connection_close,
            }));
        }
        let n = sock.read(&mut tmp).await?;
        if n == 0 {
            return Ok(None);
        }
        buf.extend_from_slice(&tmp[..n]);
        if buf.len() > 64 * 1024 {
            return Ok(None);
        }
    }
}

fn parse_range(spec: &str, total: u64) -> Option<(u64, u64)> {
    let v = spec.strip_prefix("bytes=")?;
    let (s, e) = v.split_once('-')?;
    let start: u64 = s.trim().parse().ok()?;
    let end: u64 = if e.trim().is_empty() {
        total.saturating_sub(1)
    } else {
        e.trim().parse().ok()?
    };
    if start >= total {
        return None;
    }
    Some((start, end.min(total - 1)))
}

async fn serve_conn(mut sock: TcpStream, ctx: Arc<Ctx>) -> std::io::Result<()> {
    let mut conn_auth = auth::ConnAuth::default();
    loop {
        let Some(req) = read_request(&mut sock).await? else {
            return Ok(());
        };
        let f = &ctx.faults;
        let st = &ctx.stats;
        if req.authorization.is_some() {
            st.authorized_requests.fetch_add(1, Ordering::SeqCst);
        }
        if let Some(ra) = &f.require_auth {
            if let auth::Verdict::Challenge(values) = auth::check(
                ra,
                &req.method,
                &req.path,
                req.authorization.as_deref(),
                &mut conn_auth,
            ) {
                st.auth_challenges.fetch_add(1, Ordering::SeqCst);
                let conn = if req.connection_close || !f.keep_alive {
                    "close"
                } else {
                    "keep-alive"
                };
                let mut h = String::from("HTTP/1.1 401 Unauthorized\r\n");
                for v in values {
                    h.push_str(&format!("WWW-Authenticate: {v}\r\n"));
                }
                h.push_str(&format!("Content-Length: 0\r\nConnection: {conn}\r\n\r\n"));
                sock.write_all(h.as_bytes()).await?;
                if req.connection_close || !f.keep_alive {
                    return Ok(());
                }
                continue;
            }
        }
        if let Some((name, value)) = &f.require_header {
            let ok = req
                .headers
                .iter()
                .any(|(k, v)| k == &name.to_ascii_lowercase() && v == value);
            if !ok {
                let h = "HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
                sock.write_all(h.as_bytes()).await?;
                return Ok(());
            }
        }
        let req_no = st.requests.fetch_add(1, Ordering::SeqCst) + 1;
        let conn_hdr = if f.keep_alive && !req.connection_close {
            "keep-alive"
        } else {
            "close"
        };

        if let Some(n) = f.expire_after {
            if req_no > n {
                let h = format!(
                    "HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: {}\r\n\r\n",
                    conn_hdr
                );
                sock.write_all(h.as_bytes()).await?;
                if !f.keep_alive {
                    return Ok(());
                }
                continue;
            }
        }

        // Redirect chain: /files/x -> /r/1/files/x -> ... -> final
        if let Some(target) = &f.redirect_to {
            let h = format!(
                "HTTP/1.1 302 Found\r\nLocation: {}\r\nContent-Length: 0\r\nConnection: {}\r\n\r\n",
                target, conn_hdr
            );
            sock.write_all(h.as_bytes()).await?;
            if !f.keep_alive {
                return Ok(());
            }
            continue;
        }

        if f.redirect_hops > 0 && !req.path.starts_with("/final") {
            let hop: u32 = req
                .path
                .strip_prefix("/r/")
                .and_then(|p| p.split('/').next())
                .and_then(|n| n.parse().ok())
                .unwrap_or(0);
            let tail = req
                .path
                .trim_start_matches(&format!("/r/{}", hop))
                .to_string();
            let loc = if hop + 1 >= f.redirect_hops {
                format!("/final{}", tail)
            } else {
                format!("/r/{}{}", hop + 1, tail)
            };
            let h = format!(
                "HTTP/1.1 302 Found\r\nLocation: {}\r\nContent-Length: 0\r\nConnection: {}\r\n\r\n",
                loc, conn_hdr
            );
            sock.write_all(h.as_bytes()).await?;
            if !f.keep_alive {
                return Ok(());
            }
            continue;
        }

        let is_head = req.method.eq_ignore_ascii_case("HEAD");
        let get_no = if is_head {
            st.heads.fetch_add(1, Ordering::SeqCst);
            st.gets.load(Ordering::SeqCst)
        } else {
            st.gets.fetch_add(1, Ordering::SeqCst) + 1
        };
        if let Some(r) = &req.range {
            st.ranges.lock().unwrap().push(r.clone());
        }

        let changed = matches!(f.change_after, Some(n) if get_no > n);
        let body: Arc<Vec<u8>> = if changed {
            f.alt_body.clone().unwrap_or_else(|| Arc::clone(&ctx.body))
        } else {
            Arc::clone(&ctx.body)
        };
        let etag = if changed { "\"v2\"" } else { "\"v1\"" };
        let total = body.len() as u64;

        let mut extra = String::new();
        if !f.no_range_headers {
            extra.push_str(&format!("Accept-Ranges: bytes\r\nETag: {}\r\n", etag));
        }
        if f.fake_gzip {
            extra.push_str("Content-Encoding: gzip\r\n");
        }
        if let Some(cd) = &f.content_disposition {
            extra.push_str(&format!("Content-Disposition: {}\r\n", cd));
        }
        if let Some(ct) = &f.content_type {
            extra.push_str(&format!("Content-Type: {}\r\n", ct));
        }

        if is_head {
            let status = f.head_status.unwrap_or(200);
            let h = if status == 200 && f.head_zero_length {
                format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: 0\r\n{}Connection: {}\r\n\r\n",
                    extra, conn_hdr
                )
            } else if status == 200 && f.no_content_length {
                format!("HTTP/1.1 200 OK\r\n{}Connection: close\r\n\r\n", extra)
            } else if status == 200 {
                format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n{}Connection: {}\r\n\r\n",
                    total, extra, conn_hdr
                )
            } else {
                format!(
                    "HTTP/1.1 {} Error\r\nContent-Length: 0\r\nConnection: {}\r\n\r\n",
                    status, conn_hdr
                )
            };
            sock.write_all(h.as_bytes()).await?;
            if !f.keep_alive {
                return Ok(());
            }
            continue;
        }

        if let Some(code) = f.fail_status {
            let h = format!(
                "HTTP/1.1 {} Error\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                code
            );
            sock.write_all(h.as_bytes()).await?;
            return Ok(());
        }
        if let Some((code, secs, n)) = f.transient {
            if get_no <= n {
                let h = format!("HTTP/1.1 {} Busy\r\nRetry-After: {}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n", code, secs);
                sock.write_all(h.as_bytes()).await?;
                return Ok(());
            }
        }

        // If-Range mismatch => full 200 body (RFC 7233 §3.2)
        let if_range_ok = req.if_range.as_deref().map(|v| v == etag).unwrap_or(true);
        let range = if f.ignore_range || !if_range_ok || f.no_range_headers {
            None
        } else {
            req.range.as_deref().and_then(|r| parse_range(r, total))
        };
        if req.range.is_some()
            && range.is_none()
            && !f.ignore_range
            && if_range_ok
            && !f.no_range_headers
        {
            let h = format!("HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n", total);
            sock.write_all(h.as_bytes()).await?;
            return Ok(());
        }

        let (start, end, header) = match range {
            Some((s, e)) => (
                s,
                e,
                format!("HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {}-{}/{}\r\nContent-Length: {}\r\n{}Connection: {}\r\n\r\n", s, e, total, e - s + 1, extra, conn_hdr),
            ),
            None if f.no_content_length => (
                0,
                total.saturating_sub(1),
                format!("HTTP/1.1 200 OK\r\n{}Connection: close\r\n\r\n", extra),
            ),
            None => (0, total.saturating_sub(1), format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n{}Connection: {}\r\n\r\n", total, extra, conn_hdr)),
        };
        sock.write_all(header.as_bytes()).await?;
        if total == 0 {
            if !f.keep_alive {
                return Ok(());
            }
            continue;
        }

        let slice = &body[start as usize..=end as usize];
        let slow = f
            .slow_range
            .and_then(|(from, to, d)| (start >= from && start < to).then_some(d));
        let delay = slow.or(f.throttle_per_64k);
        let drop_at = f.drop_after_bytes.filter(|_| get_no <= f.drop_count);
        let stall_at = f.stall_after_bytes.filter(|_| get_no <= f.drop_count);
        let mut written = 0u64;
        for chunk in slice.chunks(64 * 1024) {
            if let Some((limit, hold)) = stall_at {
                if written + chunk.len() as u64 > limit {
                    let take = (limit - written) as usize;
                    sock.write_all(&chunk[..take]).await?;
                    st.body_bytes.fetch_add(take as u64, Ordering::SeqCst);
                    tokio::time::sleep(hold).await; // silent, socket still open
                    return Ok(());
                }
            }
            let chunk = match drop_at {
                Some(limit) if written + chunk.len() as u64 > limit => {
                    let take = (limit - written) as usize;
                    sock.write_all(&chunk[..take]).await?;
                    st.body_bytes.fetch_add(take as u64, Ordering::SeqCst);
                    return Ok(()); // abrupt close mid-body
                }
                _ => chunk,
            };
            let mut corrupt_buf;
            let to_write = if let Some((corrupt_pos, corrupt_val)) = f.corrupt_byte_at {
                let chunk_abs_start = start + written;
                let chunk_abs_end = chunk_abs_start + chunk.len() as u64;
                if corrupt_pos >= chunk_abs_start && corrupt_pos < chunk_abs_end {
                    corrupt_buf = chunk.to_vec();
                    corrupt_buf[(corrupt_pos - chunk_abs_start) as usize] = corrupt_val;
                    &corrupt_buf[..]
                } else {
                    chunk
                }
            } else {
                chunk
            };
            if sock.write_all(to_write).await.is_err() {
                return Ok(());
            }
            written += chunk.len() as u64;
            st.body_bytes
                .fetch_add(chunk.len() as u64, Ordering::SeqCst);
            if written < slice.len() as u64 {
                if let Some(d) = delay {
                    tokio::time::sleep(d).await;
                }
            }
        }
        if !f.keep_alive || req.connection_close {
            return Ok(());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn raw(url: &str, req: &str) -> String {
        let addr = url
            .trim_start_matches("http://")
            .split('/')
            .next()
            .unwrap()
            .to_string();
        let mut s = TcpStream::connect(addr).await.unwrap();
        s.write_all(req.as_bytes()).await.unwrap();
        let mut out = Vec::new();
        let _ = tokio::time::timeout(Duration::from_secs(2), s.read_to_end(&mut out)).await;
        String::from_utf8_lossy(&out).to_string()
    }

    #[tokio::test]
    async fn honours_range() {
        let srv = MockServer::start(fixture(1000), Faults::default()).await;
        let r = raw(
            &srv.url,
            "GET /files/fixture.bin HTTP/1.1\r\nRange: bytes=10-19\r\n\r\n",
        )
        .await;
        assert!(r.starts_with("HTTP/1.1 206"));
        assert!(r.contains("Content-Range: bytes 10-19/1000"));
    }

    #[tokio::test]
    async fn ignore_range_returns_200() {
        let srv = MockServer::start(
            fixture(1000),
            Faults {
                ignore_range: true,
                ..Default::default()
            },
        )
        .await;
        let r = raw(
            &srv.url,
            "GET /files/fixture.bin HTTP/1.1\r\nRange: bytes=10-19\r\n\r\n",
        )
        .await;
        assert!(r.starts_with("HTTP/1.1 200"));
        assert!(r.contains("Content-Length: 1000"));
    }

    #[tokio::test]
    async fn head_blocked() {
        let srv = MockServer::start(
            fixture(10),
            Faults {
                head_status: Some(405),
                ..Default::default()
            },
        )
        .await;
        let r = raw(&srv.url, "HEAD /files/fixture.bin HTTP/1.1\r\n\r\n").await;
        assert!(r.starts_with("HTTP/1.1 405"));
    }

    #[tokio::test]
    async fn transient_then_ok() {
        let srv = MockServer::start(
            fixture(10),
            Faults {
                transient: Some((503, 1, 1)),
                ..Default::default()
            },
        )
        .await;
        assert!(raw(&srv.url, "GET /files/fixture.bin HTTP/1.1\r\n\r\n")
            .await
            .starts_with("HTTP/1.1 503"));
        assert!(raw(&srv.url, "GET /files/fixture.bin HTTP/1.1\r\n\r\n")
            .await
            .starts_with("HTTP/1.1 200"));
    }

    #[tokio::test]
    async fn redirect_chain() {
        let srv = MockServer::start(
            fixture(10),
            Faults {
                redirect_hops: 2,
                ..Default::default()
            },
        )
        .await;
        let r = raw(&srv.url, "GET /files/fixture.bin HTTP/1.1\r\n\r\n").await;
        assert!(r.contains("Location: /r/1/files/fixture.bin"));
        let r = raw(&srv.url, "GET /r/1/files/fixture.bin HTTP/1.1\r\n\r\n").await;
        assert!(r.contains("Location: /final/files/fixture.bin"));
    }

    #[test]
    fn fixture_is_deterministic() {
        assert_eq!(sha256_hex(&fixture(4096)), sha256_hex(&fixture(4096)));
        assert_ne!(fixture(4096)[..64], [0u8; 64][..]);
    }
}
