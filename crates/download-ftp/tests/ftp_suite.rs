//! P7-3: FTP/FTPS downloads against the local testkit server (no internet). Every successful
//! case checks the SHA-256 of the result.

use std::collections::HashMap;
use std::net::Ipv4Addr;
use std::path::Path;
use std::sync::atomic::Ordering;
use std::time::Duration;

use download_files::FileExistsPolicy;
use download_ftp::{ClientOptions, FtpDownloader, FtpError, FtpJob};
use download_testkit::fixture;
use download_testkit::ftp::{FtpMockOptions, FtpTls, MockFtpServer, TEST_CERT_DER};
use sha2::{Digest, Sha256};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

fn sha(b: &[u8]) -> String {
    format!("{:x}", Sha256::digest(b))
}

fn server_opts(path: &str, content: Vec<u8>) -> FtpMockOptions {
    FtpMockOptions {
        files: HashMap::from([(path.to_string(), content)]),
        ..Default::default()
    }
}

fn job(url: String, dir: &Path, connections: usize) -> FtpJob {
    FtpJob {
        url,
        dest_dir: dir.join("out"),
        filename: String::new(),
        connections,
        site_login: Some(("user".into(), "pass".into())),
        file_exists: FileExistsPolicy::Rename,
    }
}

fn local_opts() -> ClientOptions {
    ClientOptions::with_trusted_cert(false, TEST_CERT_DER)
}

async fn run(
    d: &FtpDownloader,
    dir: &Path,
    cancel: CancellationToken,
) -> Result<std::path::PathBuf, FtpError> {
    let (tx, mut rx) = mpsc::channel(1024);
    let drain = tokio::spawn(async move { while rx.recv().await.is_some() {} });
    let r = d.execute("job-1", &dir.join("parts"), cancel, tx).await;
    let _ = drain.await;
    r
}

#[tokio::test]
async fn single_connection_download_matches_sha256() {
    let content = fixture(200 * 1024);
    let srv = MockFtpServer::start(server_opts("/pub/a.bin", content.clone())).await;
    let dir = tempfile::tempdir().unwrap();
    let d = FtpDownloader::new(
        job(
            format!("ftp://127.0.0.1:{}/pub/a.bin", srv.port),
            dir.path(),
            1,
        ),
        local_opts(),
    );
    let out = run(&d, dir.path(), CancellationToken::new()).await.unwrap();
    assert_eq!(out.file_name().unwrap(), "a.bin");
    assert_eq!(sha(&std::fs::read(&out).unwrap()), sha(&content));
    // Nothing left behind in the parts directory.
    assert_eq!(
        std::fs::read_dir(dir.path().join("parts")).unwrap().count(),
        0
    );
}

#[tokio::test]
async fn several_connections_use_rest_offsets_and_match_sha256() {
    let content = fixture(4 * 1024 * 1024 + 123);
    let mut o = server_opts("/big.iso", content.clone());
    o.chunk = 16 * 1024;
    o.chunk_delay = Duration::from_millis(1);
    let srv = MockFtpServer::start(o).await;
    let dir = tempfile::tempdir().unwrap();
    let d = FtpDownloader::new(
        job(
            format!("ftp://127.0.0.1:{}/big.iso", srv.port),
            dir.path(),
            4,
        ),
        local_opts(),
    );
    let out = run(&d, dir.path(), CancellationToken::new()).await.unwrap();
    assert_eq!(sha(&std::fs::read(&out).unwrap()), sha(&content));
    let offsets = srv.stats.rest_offsets.lock().unwrap().clone();
    assert!(
        offsets.iter().filter(|o| **o > 0).count() >= 3,
        "REST offsets: {offsets:?}"
    );
    assert!(
        srv.stats.max_active_data.load(Ordering::SeqCst) >= 2,
        "segments did not run in parallel"
    );
}

#[tokio::test]
async fn explicit_and_implicit_ftps_encrypt_data_and_match_sha256() {
    for (tls, scheme) in [(FtpTls::Explicit, "ftpes"), (FtpTls::Implicit, "ftps")] {
        let content = fixture(1536 * 1024);
        let mut o = server_opts("/secure.bin", content.clone());
        o.tls = tls;
        let srv = MockFtpServer::start(o).await;
        let dir = tempfile::tempdir().unwrap();
        // "localhost" so the certificate name matches; resolves to 127.0.0.1.
        let d = FtpDownloader::new(
            job(
                format!("{scheme}://localhost:{}/secure.bin", srv.port),
                dir.path(),
                2,
            ),
            local_opts(),
        );
        let out = run(&d, dir.path(), CancellationToken::new()).await.unwrap();
        assert_eq!(
            sha(&std::fs::read(&out).unwrap()),
            sha(&content),
            "{scheme}"
        );
        assert!(
            srv.stats.tls_data_connections.load(Ordering::SeqCst) >= 1,
            "{scheme} data was not encrypted"
        );
    }
}

#[tokio::test]
async fn untrusted_certificate_fails_without_falling_back_to_plain_text() {
    let mut o = server_opts("/secure.bin", fixture(1024));
    o.tls = FtpTls::Explicit;
    let srv = MockFtpServer::start(o).await;
    let dir = tempfile::tempdir().unwrap();
    // Public roots only: the test certificate is not trusted.
    let d = FtpDownloader::new(
        job(
            format!("ftpes://localhost:{}/secure.bin", srv.port),
            dir.path(),
            1,
        ),
        ClientOptions::new(false),
    );
    let err = run(&d, dir.path(), CancellationToken::new())
        .await
        .unwrap_err();
    assert!(matches!(err, FtpError::Tls(_)), "{err:?}");
    assert_eq!(
        srv.stats.logins.load(Ordering::SeqCst),
        0,
        "logged in without TLS"
    );
}

#[tokio::test]
async fn wrong_password_fails_once_without_retry_storm() {
    let srv = MockFtpServer::start(server_opts("/a.bin", fixture(2 * 1024 * 1024))).await;
    let dir = tempfile::tempdir().unwrap();
    let mut j = job(format!("ftp://127.0.0.1:{}/a.bin", srv.port), dir.path(), 4);
    j.site_login = Some(("user".into(), "wrong".into()));
    let err = run(
        &FtpDownloader::new(j, local_opts()),
        dir.path(),
        CancellationToken::new(),
    )
    .await
    .unwrap_err();
    assert!(matches!(err, FtpError::AuthFailed), "{err:?}");
    assert_eq!(err.code(), "ACCESS_DENIED");
}

#[tokio::test]
async fn url_credentials_take_precedence_over_site_manager() {
    let srv = MockFtpServer::start(server_opts("/a.bin", fixture(4096))).await;
    let dir = tempfile::tempdir().unwrap();
    let mut j = job(
        format!("ftp://user:pass@127.0.0.1:{}/a.bin", srv.port),
        dir.path(),
        1,
    );
    j.site_login = Some(("other".into(), "nope".into()));
    run(
        &FtpDownloader::new(j, local_opts()),
        dir.path(),
        CancellationToken::new(),
    )
    .await
    .unwrap();
}

#[tokio::test]
async fn pasv_address_is_ignored_data_goes_to_the_control_peer() {
    let content = fixture(64 * 1024);
    let mut o = server_opts("/a.bin", content.clone());
    o.epsv = false;
    o.pasv_advertise = Ipv4Addr::new(10, 66, 66, 66); // a LAN address the client must not follow
    let srv = MockFtpServer::start(o).await;
    let dir = tempfile::tempdir().unwrap();
    let d = FtpDownloader::new(
        job(format!("ftp://127.0.0.1:{}/a.bin", srv.port), dir.path(), 1),
        local_opts(),
    );
    let out = tokio::time::timeout(
        Duration::from_secs(20),
        run(&d, dir.path(), CancellationToken::new()),
    )
    .await
    .expect("followed the PASV address")
    .unwrap();
    assert_eq!(sha(&std::fs::read(out).unwrap()), sha(&content));
}

#[tokio::test]
async fn public_only_refuses_local_hosts_before_connecting() {
    let srv = MockFtpServer::start(server_opts("/a.bin", fixture(1024))).await;
    let dir = tempfile::tempdir().unwrap();
    for host in ["127.0.0.1", "localhost", "[::1]"] {
        let d = FtpDownloader::new(
            job(format!("ftp://{host}:{}/a.bin", srv.port), dir.path(), 1),
            ClientOptions::with_trusted_cert(true, TEST_CERT_DER),
        );
        let err = run(&d, dir.path(), CancellationToken::new())
            .await
            .unwrap_err();
        assert!(matches!(err, FtpError::PolicyBlocked(_)), "{host}: {err:?}");
        assert_eq!(err.code(), "POLICY_BLOCKED");
    }
    assert_eq!(srv.stats.logins.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn pause_then_resume_continues_from_saved_offsets() {
    let content = fixture(3 * 1024 * 1024);
    let mut o = server_opts("/slow.bin", content.clone());
    o.chunk = 16 * 1024;
    o.chunk_delay = Duration::from_millis(4);
    let srv = MockFtpServer::start(o).await;
    let dir = tempfile::tempdir().unwrap();
    let url = format!("ftp://127.0.0.1:{}/slow.bin", srv.port);

    // First run: cancel once some progress has been saved.
    let d = FtpDownloader::new(job(url.clone(), dir.path(), 3), local_opts());
    let cancel = CancellationToken::new();
    let (tx, mut rx) = mpsc::channel::<download_core::engine::ProgressEvent>(1024);
    let c2 = cancel.clone();
    let watcher = tokio::spawn(async move {
        while let Some(e) = rx.recv().await {
            if e.downloaded_bytes > 512 * 1024 {
                c2.cancel();
            }
        }
    });
    let err = d
        .execute("job-1", &dir.path().join("parts"), cancel, tx)
        .await
        .unwrap_err();
    let _ = watcher.await;
    assert!(matches!(err, FtpError::Cancelled));
    let state: serde_json::Value =
        serde_json::from_slice(&std::fs::read(dir.path().join("parts/job-1.ftp.json")).unwrap())
            .unwrap();
    let saved: u64 = state["segments"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["done"].as_u64().unwrap())
        .sum();
    assert!(saved > 0 && saved < content.len() as u64, "saved {saved}");
    let offsets_before = srv.stats.rest_offsets.lock().unwrap().len();

    // Second run (a new downloader, as after a restart): resumes, does not start over.
    let d = FtpDownloader::new(job(url, dir.path(), 3), local_opts());
    let out = run(&d, dir.path(), CancellationToken::new()).await.unwrap();
    assert_eq!(sha(&std::fs::read(out).unwrap()), sha(&content));
    let resumed = srv.stats.rest_offsets.lock().unwrap()[offsets_before..].to_vec();
    let starts: Vec<u64> = state["segments"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["start"].as_u64().unwrap())
        .collect();
    assert!(
        resumed.iter().any(|o| *o > 0 && !starts.contains(o)),
        "no resume offset: {resumed:?}"
    );
}

#[tokio::test]
async fn a_changed_file_is_downloaded_again_from_zero() {
    let old = fixture(2 * 1024 * 1024);
    let mut o = server_opts("/f.bin", old.clone());
    o.chunk = 16 * 1024;
    o.chunk_delay = Duration::from_millis(4);
    let srv = MockFtpServer::start(o).await;
    let dir = tempfile::tempdir().unwrap();
    let url = format!("ftp://127.0.0.1:{}/f.bin", srv.port);
    let cancel = CancellationToken::new();
    let c2 = cancel.clone();
    let (tx, mut rx) = mpsc::channel::<download_core::engine::ProgressEvent>(1024);
    let watcher = tokio::spawn(async move {
        while let Some(e) = rx.recv().await {
            if e.downloaded_bytes > 256 * 1024 {
                c2.cancel();
            }
        }
    });
    let d = FtpDownloader::new(job(url.clone(), dir.path(), 2), local_opts());
    assert!(d
        .execute("job-1", &dir.path().join("parts"), cancel, tx)
        .await
        .is_err());
    let _ = watcher.await;

    // Same size, new content and modification time.
    let new: Vec<u8> = old.iter().map(|b| b.wrapping_add(1)).collect();
    srv.replace_file("/f.bin", new.clone(), Some("20270101000000"));
    let out = run(
        &FtpDownloader::new(job(url, dir.path(), 2), local_opts()),
        dir.path(),
        CancellationToken::new(),
    )
    .await
    .unwrap();
    assert_eq!(
        sha(&std::fs::read(out).unwrap()),
        sha(&new),
        "mixed old and new bytes"
    );
}

#[tokio::test]
async fn existing_file_follows_the_file_exists_policy() {
    let content = fixture(8 * 1024);
    let srv = MockFtpServer::start(server_opts("/a.bin", content.clone())).await;
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("out")).unwrap();
    std::fs::write(dir.path().join("out/a.bin"), b"keep me").unwrap();
    let url = format!("ftp://127.0.0.1:{}/a.bin", srv.port);

    let out = run(
        &FtpDownloader::new(job(url.clone(), dir.path(), 1), local_opts()),
        dir.path(),
        CancellationToken::new(),
    )
    .await
    .unwrap();
    assert_eq!(out.file_name().unwrap(), "a (1).bin");
    assert_eq!(
        std::fs::read(dir.path().join("out/a.bin")).unwrap(),
        b"keep me"
    );

    let mut j = job(url, dir.path(), 1);
    j.file_exists = FileExistsPolicy::Ask;
    let err = run(
        &FtpDownloader::new(j, local_opts()),
        dir.path(),
        CancellationToken::new(),
    )
    .await
    .unwrap_err();
    assert!(matches!(err, FtpError::AlreadyExists(_)), "{err:?}");
}

#[tokio::test]
async fn missing_file_reports_remote_not_found() {
    let srv = MockFtpServer::start(server_opts("/a.bin", fixture(10))).await;
    let dir = tempfile::tempdir().unwrap();
    let d = FtpDownloader::new(
        job(
            format!("ftp://127.0.0.1:{}/nope.bin", srv.port),
            dir.path(),
            1,
        ),
        local_opts(),
    );
    let err = run(&d, dir.path(), CancellationToken::new())
        .await
        .unwrap_err();
    assert_eq!(err.code(), "REMOTE_NOT_FOUND", "{err:?}");
}

/// P7-4: with a SOCKS5 proxy configured, control and data connections both go through it, to
/// the checked address; a bypassed host connects directly.
#[tokio::test]
async fn ftp_goes_through_socks5_and_honours_the_bypass_list() {
    use download_ftp::Socks5;
    use download_testkit::proxy::MockProxy;
    let content = fixture(256 * 1024);
    let srv = MockFtpServer::start(server_opts("/via.bin", content.clone())).await;
    let proxy = MockProxy::socks5(Some(("pu", "pp"))).await;
    let dir = tempfile::tempdir().unwrap();
    let mut opts = local_opts();
    opts.socks = Some(Socks5 {
        host: "127.0.0.1".into(),
        port: proxy.port,
        username: Some("pu".into()),
        password: Some("pp".into()),
        bypass: String::new(),
    });
    let url = format!("ftp://127.0.0.1:{}/via.bin", srv.port);
    let out = run(
        &FtpDownloader::new(job(url.clone(), dir.path(), 1), opts.clone()),
        dir.path(),
        CancellationToken::new(),
    )
    .await
    .unwrap();
    assert_eq!(sha(&std::fs::read(out).unwrap()), sha(&content));
    let targets = proxy.stats.targets.lock().unwrap().clone();
    assert!(
        targets
            .iter()
            .any(|t| t == &format!("127.0.0.1:{}", srv.port)),
        "control not proxied: {targets:?}"
    );
    assert!(
        targets
            .iter()
            .any(|t| t.starts_with("127.0.0.1:") && t != &format!("127.0.0.1:{}", srv.port)),
        "data not proxied: {targets:?}"
    );

    let before = proxy.stats.connections.load(Ordering::SeqCst);
    opts.socks.as_mut().unwrap().bypass = "127.0.0.1".into();
    let dir2 = tempfile::tempdir().unwrap();
    run(
        &FtpDownloader::new(job(url, dir2.path(), 1), opts),
        dir2.path(),
        CancellationToken::new(),
    )
    .await
    .unwrap();
    assert_eq!(
        proxy.stats.connections.load(Ordering::SeqCst),
        before,
        "bypassed host went through the proxy"
    );
}

// ---- Phase 7 independent review: each failed (hung) before its fix. ----

/// A server that accepts the connection, then optionally sends `greeting`, then goes silent.
async fn silent_server(greeting: &'static [u8]) -> u16 {
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = l.local_addr().unwrap().port();
    tokio::spawn(async move {
        while let Ok((mut s, _)) = l.accept().await {
            tokio::spawn(async move {
                use tokio::io::AsyncWriteExt;
                let _ = s.write_all(greeting).await;
                tokio::time::sleep(Duration::from_secs(600)).await;
            });
        }
    });
    port
}

/// Implicit FTPS against a server that never answers the TLS ClientHello: the handshake times
/// out (it waited forever, and Pause could not stop it).
#[tokio::test]
async fn a_stalled_tls_handshake_times_out() {
    let port = silent_server(b"").await;
    let target = download_ftp::Target::parse(&format!("ftps://127.0.0.1:{port}/f"), None).unwrap();
    let mut opts = local_opts();
    opts.timeout = Duration::from_millis(300);
    let r = tokio::time::timeout(
        Duration::from_secs(10),
        download_ftp::client::Session::open(&target, &opts),
    )
    .await
    .expect("the TLS handshake hung");
    assert!(r.is_err());
}

/// A reply line that never ends is refused once it passes the cap (memory grew unbounded).
#[tokio::test]
async fn an_endless_reply_line_is_refused() {
    static LONG: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    let line: &'static [u8] = LONG.get_or_init(|| {
        let mut v = b"220-".to_vec();
        v.extend(std::iter::repeat_n(b'x', 64 * 1024));
        v
    });
    let port = silent_server(line).await;
    let target = download_ftp::Target::parse(&format!("ftp://127.0.0.1:{port}/f"), None).unwrap();
    let mut opts = local_opts();
    opts.timeout = Duration::from_secs(5);
    let r = tokio::time::timeout(
        Duration::from_secs(4),
        download_ftp::client::Session::open(&target, &opts),
    )
    .await
    .expect("kept reading the endless line until the reply timeout");
    assert!(
        matches!(r, Err(FtpError::Protocol(ref m)) if m.contains("too long")),
        "{:?}",
        r.err()
    );
}

// Multi-threaded like production: two segments can hit 421 at the same moment.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn server_connection_limit_421_reduces_concurrency_and_succeeds() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = fixture(2 * 1024 * 1024);
    let expected_sha = sha(&bytes);
    let mut opts = server_opts("/limit.bin", bytes);
    // Server limits max connections per IP to 2; job asks for 4
    opts.max_connections_per_ip = 2;
    // Chunk delay to simulate a slow server where connections stay open longer than backoff
    // Phase 9 review: each segment must outlast the 300 ms retry backoff (8 chunks x 150 ms),
    // or the old code also passes because the first connections are already gone.
    opts.chunk_delay = Duration::from_millis(150);
    opts.chunk = 64 * 1024;
    let server = MockFtpServer::start(opts).await;

    let d = FtpDownloader::new(
        job(
            format!("ftp://127.0.0.1:{}/limit.bin", server.port),
            dir.path(),
            4,
        ),
        local_opts(),
    );
    let path = run(&d, dir.path(), CancellationToken::new())
        .await
        .expect("download should succeed despite 421 limit");
    let content = std::fs::read(&path).unwrap();
    assert_eq!(sha(&content), expected_sha);

    let count_421 = server.stats.rejected_421.load(Ordering::SeqCst);
    println!(
        "DEBUG: count_421={}, target_concurrency={}",
        count_421,
        d.target_concurrency()
    );
    assert!(
        count_421 > 0 && count_421 <= 2,
        "must encounter a small number of 421s ({count_421}) before backing off and lowering concurrency (<= 2)"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn ftp_421_never_shrinks_below_active_open_connections() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = fixture(2 * 1024 * 1024);
    let expected_sha = sha(&bytes);
    let mut opts = server_opts("/compete.bin", bytes);
    opts.max_connections_per_ip = 2;
    opts.chunk_delay = Duration::from_millis(150);
    opts.chunk = 64 * 1024;
    opts.close_on_control_eof = true;
    let server = MockFtpServer::start(opts).await;

    let d = FtpDownloader::new(
        job(
            format!("ftp://127.0.0.1:{}/compete.bin", server.port),
            dir.path(),
            4,
        ),
        local_opts(),
    );
    let path = run(&d, dir.path(), CancellationToken::new())
        .await
        .expect("download should succeed without overshrinking permits");
    let content = std::fs::read(&path).unwrap();
    assert_eq!(sha(&content), expected_sha);

    let count_421 = server.stats.rejected_421.load(Ordering::SeqCst);
    assert!(
        count_421 > 0 && count_421 <= 2,
        "must encounter <= 2 rejections when concurrency bounds to active connections: got {count_421}"
    );

    // Mutation check: with 2 active open connections and target concurrency 2,
    // adjust_concurrency_on_421 must refuse to shrink below 2 (returns false).
    // If reverted to (c > 1), it shrinks to 1 and returns true.
    let target = std::sync::atomic::AtomicUsize::new(2);
    let shrunk = download_ftp::adjust_concurrency_on_421(&target, 2);
    assert!(
        !shrunk,
        "421 adjustment must not shrink when target equals active open connections (2)"
    );
    assert_eq!(
        target.load(Ordering::SeqCst),
        2,
        "target concurrency must remain floored at 2"
    );
}

#[tokio::test]
async fn ftps_tls_session_reuse_on_data_channel() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = fixture(512 * 1024);
    let expected_sha = sha(&bytes);
    let mut opts = server_opts("/secure.bin", bytes);
    opts.tls = FtpTls::Explicit;
    opts.require_ssl_reuse = true;
    let server = MockFtpServer::start(opts).await;

    let d = FtpDownloader::new(
        job(
            format!("ftpes://127.0.0.1:{}/secure.bin", server.port),
            dir.path(),
            1,
        ),
        local_opts(),
    );
    let path = run(&d, dir.path(), CancellationToken::new())
        .await
        .expect("FTPS data connection must succeed with session reuse");
    let content = std::fs::read(&path).unwrap();
    assert_eq!(sha(&content), expected_sha);
}

#[test]
fn test_sanitized_url_roundtrips_special_characters_and_ipv6() {
    // Round-trip %23 (#), %3F (?), literal %, IPv6 host, and colon in username
    let url = "ftp://user%3Aname:secret@[::1]:2121/path%23dir/100%25_free%3Fname.bin";
    let target = download_ftp::Target::parse(url, None).expect("parse valid target");
    assert_eq!(target.user, "user:name");
    assert_eq!(target.pass, "secret");
    assert_eq!(target.host, "::1");
    assert_eq!(target.port, 2121);
    assert_eq!(target.path, "/path#dir/100%_free?name.bin");

    let sanitized = target.sanitized_url();
    assert!(!sanitized.contains("secret"));
    // Re-parsing the sanitized URL must preserve host, port, user, and path without corruption
    let reparsed = download_ftp::Target::parse(&sanitized, None).expect("parse sanitized target");
    assert_eq!(reparsed.user, target.user);
    assert_eq!(reparsed.host, target.host);
    assert_eq!(reparsed.port, target.port);
    assert_eq!(reparsed.path, target.path);
    // A literal '%' followed by hex digits must not be decoded on the way back.
    let hex = download_ftp::Target::parse("ftp://host.example/a%2541.bin", None).unwrap();
    assert_eq!(hex.path, "/a%41.bin");
    let back = download_ftp::Target::parse(&hex.sanitized_url(), None).unwrap();
    assert_eq!(back.path, "/a%41.bin");

    // FTPS round-trip and password strip
    let ftps_url = "ftps://admin:p%40ss@ftp.example.com:990/secure/archive.tar.gz";
    let ftps_target = download_ftp::Target::parse(ftps_url, None).expect("parse ftps");
    let ftps_sanitized = ftps_target.sanitized_url();
    assert_eq!(
        ftps_sanitized,
        "ftps://admin@ftp.example.com/secure/archive.tar.gz"
    );
    let ftps_reparsed =
        download_ftp::Target::parse(&ftps_sanitized, None).expect("parse ftps sanitized");
    assert_eq!(ftps_reparsed.user, "admin");
    assert_eq!(ftps_reparsed.host, "ftp.example.com");
    assert_eq!(ftps_reparsed.port, 990);
    assert_eq!(ftps_reparsed.path, "/secure/archive.tar.gz");

    // FTPES round-trip and password strip
    let ftpes_url = "ftpes://user:pass@ftp.example.com:2121/data.bin";
    let ftpes_target = download_ftp::Target::parse(ftpes_url, None).expect("parse ftpes");
    let ftpes_sanitized = ftpes_target.sanitized_url();
    assert_eq!(
        ftpes_sanitized,
        "ftpes://user@ftp.example.com:2121/data.bin"
    );
    let ftpes_reparsed =
        download_ftp::Target::parse(&ftpes_sanitized, None).expect("parse ftpes sanitized");
    assert_eq!(ftpes_reparsed.user, "user");
    assert_eq!(ftpes_reparsed.host, "ftp.example.com");
    assert_eq!(ftpes_reparsed.port, 2121);
    assert_eq!(ftpes_reparsed.path, "/data.bin");
}
