//! P7-5: logins answer the server's 401 challenge: Basic, Digest (MD5, SHA-256) and NTLMv2
//! per connection. The mock server verifies each scheme independently. Local servers only.

use download_http::{CredentialProvider, HttpClient, HttpError, RequestAuth, ResolvedSiteLogin};
use download_testkit::auth::RequireAuth;
use download_testkit::{fixture, sha256_hex, Faults, MockServer};
use std::sync::atomic::Ordering;
use std::sync::Arc;

fn login(user: &str, pass: &str) -> CredentialProvider {
    let (u, p) = (user.to_string(), pass.to_string());
    Arc::new(move |host: &str| {
        (host == "127.0.0.1").then(|| ResolvedSiteLogin {
            username: u.clone(),
            password: p.clone(),
            allow_unencrypted_http: false,
        })
    })
}

async fn server(require: RequireAuth, body: Vec<u8>) -> MockServer {
    MockServer::start(
        body,
        Faults {
            require_auth: Some(require),
            keep_alive: true,
            ..Default::default()
        },
    )
    .await
}

/// Downloads the whole body as four parallel ranges and checks its SHA-256.
async fn fetch_in_parallel(c: &HttpClient, srv: &MockServer, body: &[u8]) {
    let total = body.len() as u64;
    let q = total / 4;
    let mut tasks = Vec::new();
    for i in 0..4u64 {
        let (c, url) = (c.clone(), srv.url.clone());
        let end = if i == 3 { total - 1 } else { (i + 1) * q - 1 };
        tasks.push(tokio::spawn(async move {
            let r = c
                .fetch_range(&url, i * q, Some(end), None)
                .await
                .expect("range");
            r.bytes().await.unwrap().to_vec()
        }));
    }
    let mut all = Vec::new();
    for t in tasks {
        all.extend(t.await.unwrap());
    }
    assert_eq!(sha256_hex(&all), sha256_hex(body));
}

#[tokio::test]
async fn basic_login_is_sent_only_after_the_challenge() {
    let body = fixture(64 * 1024);
    let srv = server(
        RequireAuth::Basic {
            user: "u".into(),
            pass: "p w".into(),
        },
        body.clone(),
    )
    .await;
    let c = HttpClient::new().unwrap();
    // No login known: the 401 is reported.
    match c.probe(&srv.url).await {
        Err(HttpError::HttpStatus { code: 401, .. }) => {}
        other => panic!("expected 401, got {other:?}"),
    }
    c.set_credential_provider(Some(login("u", "p w")));
    assert_eq!(
        c.probe(&srv.url).await.unwrap().total_bytes,
        Some(64 * 1024)
    );
    fetch_in_parallel(&c, &srv, &body).await;
}

#[tokio::test]
async fn digest_md5_and_sha256_download_with_one_challenge_per_origin() {
    for sha256 in [false, true] {
        let body = fixture(256 * 1024);
        let srv = server(
            RequireAuth::Digest {
                user: "Mufasa".into(),
                pass: "Circle of Life".into(),
                sha256,
            },
            body.clone(),
        )
        .await;
        let c = HttpClient::new().unwrap();
        c.set_credential_provider(Some(login("Mufasa", "Circle of Life")));
        c.probe(&srv.url)
            .await
            .unwrap_or_else(|e| panic!("sha256={sha256}: {e}"));
        let after_probe = srv.stats.auth_challenges.load(Ordering::SeqCst);
        fetch_in_parallel(&c, &srv, &body).await;
        // Later requests answer up front (nonce count), not one 401 per segment.
        assert_eq!(
            srv.stats.auth_challenges.load(Ordering::SeqCst),
            after_probe,
            "sha256={sha256}"
        );
    }
}

#[tokio::test]
async fn ntlm_authenticates_every_parallel_connection() {
    let body = fixture(512 * 1024);
    let srv = server(
        RequireAuth::Ntlm {
            user: r"CORP\alice".into(),
            pass: "Ntlm-Pa55".into(),
        },
        body.clone(),
    )
    .await;
    let c = HttpClient::new().unwrap();
    c.set_credential_provider(Some(login(r"CORP\alice", "Ntlm-Pa55")));
    assert_eq!(
        c.probe(&srv.url).await.unwrap().total_bytes,
        Some(512 * 1024)
    );
    fetch_in_parallel(&c, &srv, &body).await;
}

#[tokio::test]
async fn wrong_password_fails_without_looping() {
    for require in [
        RequireAuth::Digest {
            user: "u".into(),
            pass: "right".into(),
            sha256: false,
        },
        RequireAuth::Ntlm {
            user: "u".into(),
            pass: "right".into(),
        },
        RequireAuth::Basic {
            user: "u".into(),
            pass: "right".into(),
        },
    ] {
        let srv = server(require.clone(), fixture(1024)).await;
        let c = HttpClient::new().unwrap();
        c.set_credential_provider(Some(login("u", "wrong")));
        match c.fetch_range(&srv.url, 0, Some(10), None).await {
            Err(HttpError::HttpStatus { code: 401, .. }) => {}
            other => panic!("{require:?}: expected 401, got {other:?}"),
        }
        assert!(
            srv.stats.auth_challenges.load(Ordering::SeqCst) <= 3,
            "{require:?} kept retrying"
        );
    }
}

#[tokio::test]
async fn no_password_goes_to_a_server_that_did_not_ask() {
    let srv = MockServer::start(fixture(4096), Faults::default()).await;
    let c = HttpClient::new().unwrap();
    c.set_credential_provider(Some(login("u", "secret")));
    c.probe(&srv.url).await.unwrap();
    c.fetch_range(&srv.url, 0, None, None).await.unwrap();
    assert_eq!(srv.stats.authorized_requests.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn login_on_the_job_wins_over_the_site_manager() {
    let srv = server(
        RequireAuth::Basic {
            user: "job".into(),
            pass: "jp".into(),
        },
        fixture(1024),
    )
    .await;
    let c = HttpClient::new().unwrap();
    c.set_credential_provider(Some(login("site", "sp")));
    let auth = RequestAuth::new(Some("job"), Some("jp"));
    c.probe_with_auth(&srv.url, Some(&auth)).await.unwrap();
}

#[tokio::test]
async fn answer_401_after_redirect_with_new_hosts_login() {
    let srv_dest = server(
        RequireAuth::Basic {
            user: "dest_user".into(),
            pass: "dest_pass".into(),
        },
        fixture(2048),
    )
    .await;

    let srv_orig = MockServer::start(
        Vec::new(),
        Faults {
            redirect_to: Some(srv_dest.url.clone()),
            ..Default::default()
        },
    )
    .await;

    let c = HttpClient::new().unwrap();
    // Credential provider returns credentials matching the dest server's host/port or name
    c.set_credential_provider(Some(Arc::new(move |host: &str| {
        if host == "127.0.0.1" {
            Some(ResolvedSiteLogin {
                username: "dest_user".into(),
                password: "dest_pass".into(),
                allow_unencrypted_http: false,
            })
        } else {
            None
        }
    })));

    let probe = c
        .probe(&srv_orig.url)
        .await
        .expect("probe redirected and authed");
    assert_eq!(probe.total_bytes, Some(2048));
    assert!(srv_dest.stats.authorized_requests.load(Ordering::SeqCst) > 0);
}

#[tokio::test]
async fn no_basic_auth_over_plain_http_without_opt_in() {
    let srv = server(
        RequireAuth::Basic {
            user: "u".into(),
            pass: "p".into(),
        },
        fixture(1024),
    )
    .await;

    let proxy = download_testkit::proxy::MockProxy::http().await;
    let proxy_cfg = download_http::ProxyConfig::Manual(download_http::ManualProxy {
        kind: download_http::ProxyKind::Http,
        host: "127.0.0.1".into(),
        port: proxy.port,
        username: None,
        password: None,
        bypass: String::new(),
    });
    let c = HttpClient::new().unwrap();
    c.set_proxy(proxy_cfg).unwrap();

    // 1. Without allow_unencrypted_http, remote plain HTTP host refuses basic auth
    c.set_credential_provider(Some(Arc::new(move |_host: &str| {
        Some(ResolvedSiteLogin {
            username: "u".into(),
            password: "p".into(),
            allow_unencrypted_http: false,
        })
    })));

    let srv_port = reqwest::Url::parse(&srv.url).unwrap().port().unwrap();
    let remote_url = format!("http://remote.insecure.corp:{}/file", srv_port);
    let err = c.probe(&remote_url).await.unwrap_err();
    assert!(
        matches!(err, HttpError::HttpStatus { code: 401, .. }),
        "refused without allow_unencrypted_http: {err:?}"
    );

    // 2. With allow_unencrypted_http = true on Site Manager credential, it succeeds
    c.set_credential_provider(Some(Arc::new(move |_host: &str| {
        Some(ResolvedSiteLogin {
            username: "u".into(),
            password: "p".into(),
            allow_unencrypted_http: true,
        })
    })));

    let probe_opted = c.probe(&remote_url).await.expect("opted-in succeeds");
    assert_eq!(probe_opted.total_bytes, Some(1024));

    // 3. When proxy is in between, even loopback URL refuses basic auth without allow_unencrypted_http
    c.set_credential_provider(Some(Arc::new(move |_host: &str| {
        Some(ResolvedSiteLogin {
            username: "u".into(),
            password: "p".into(),
            allow_unencrypted_http: false,
        })
    })));
    let loopback_url = format!("http://127.0.0.1:{}/file", srv_port);
    let loopback_err = c.probe(&loopback_url).await.unwrap_err();
    assert!(
        matches!(loopback_err, HttpError::HttpStatus { code: 401, .. }),
        "loopback must refuse basic auth over plain http when proxy is in between: {loopback_err:?}"
    );
}

/// Raw HTTP fixtures for the redirect-then-401 path: `localhost:A` answers 302 to
/// `127.0.0.1:B/file` (a different host), and B demands Basic auth. B records every request head.
mod redirect_fixture {
    use std::sync::{Arc, Mutex};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    pub type Heads = Arc<Mutex<Vec<String>>>;

    async fn head(stream: &mut tokio::net::TcpStream) -> String {
        let mut buf = vec![0u8; 8192];
        let n = stream.read(&mut buf).await.unwrap_or(0);
        String::from_utf8_lossy(&buf[..n]).to_ascii_lowercase()
    }

    pub async fn start() -> (String, Heads) {
        let dest = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let dest_url = format!(
            "http://127.0.0.1:{}/file",
            dest.local_addr().unwrap().port()
        );
        let heads: Heads = Arc::default();
        let log = heads.clone();
        tokio::spawn(async move {
            while let Ok((mut s, _)) = dest.accept().await {
                let h = head(&mut s).await;
                log.lock().unwrap().push(h.clone());
                let resp = if h.contains("\r\nauthorization: basic") {
                    "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 4-7/8\r\nContent-Length: 4\r\nETag: \"v1\"\r\nConnection: close\r\n\r\nEFGH".to_string()
                } else {
                    "HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: Basic realm=\"b\"\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_string()
                };
                let _ = s.write_all(resp.as_bytes()).await;
            }
        });
        let origin = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let origin_url = format!(
            "http://localhost:{}/file",
            origin.local_addr().unwrap().port()
        );
        tokio::spawn(async move {
            while let Ok((mut s, _)) = origin.accept().await {
                let _ = head(&mut s).await;
                let resp = format!(
                    "HTTP/1.1 302 Found\r\nLocation: {dest_url}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                );
                let _ = s.write_all(resp.as_bytes()).await;
            }
        });
        (origin_url, heads)
    }
}

fn dest_login_provider(c: &HttpClient) {
    c.set_credential_provider(Some(Arc::new(|host: &str| {
        (host == "127.0.0.1").then(|| ResolvedSiteLogin {
            username: "u".to_string(),
            password: "p".to_string(),
            allow_unencrypted_http: false,
        })
    })));
}

// Review fix: after a redirect the 401 was answered with a request rebuilt from scratch that
// kept only `Range`, dropping `If-Range` and `Accept-Encoding: identity`. Without If-Range a
// changed file answers 206 and the segment mixes bytes of two versions (A5.2).
#[tokio::test]
async fn reauth_after_redirect_keeps_the_range_validators() {
    let (url, heads) = redirect_fixture::start().await;
    let c = HttpClient::new().unwrap();
    dest_login_provider(&c);
    let res = c
        .fetch_range_with_auth(&url, 4, Some(7), Some("\"v1\""), None)
        .await
        .expect("redirected range answered after 401");
    assert_eq!(res.bytes().await.unwrap().as_ref(), b"EFGH");
    let heads = heads.lock().unwrap().clone();
    let authed = heads
        .iter()
        .find(|h| h.contains("\r\nauthorization: basic"))
        .expect("an authorized request");
    assert!(authed.contains("\r\nrange: bytes=4-7"), "{authed}");
    assert!(authed.contains("\r\nif-range: \"v1\""), "{authed}");
    assert!(authed.contains("\r\naccept-encoding: identity"), "{authed}");
}

// Review fix: the job's own login and its browser cookies were sent to whatever host the
// redirect led to. A different host gets its own Site Manager login and no cookies.
#[tokio::test]
async fn reauth_after_a_cross_host_redirect_uses_that_hosts_login_only() {
    let (url, heads) = redirect_fixture::start().await;
    let c = HttpClient::new().unwrap();
    dest_login_provider(&c);
    let job = RequestAuth::new(Some("job"), Some("jobpw")).with_header("Cookie", "sid=secret");
    let res = c
        .fetch_range_with_auth(&url, 4, Some(7), None, Some(&job))
        .await
        .expect("answered with the destination's login");
    assert_eq!(res.status().as_u16(), 206);
    let heads = heads.lock().unwrap().clone();
    // base64("u:p") = dTpw, base64("job:jobpw") = am9iOmpvYnB3
    assert!(heads
        .iter()
        .any(|h| h.contains("authorization: basic dtpw")));
    for h in &heads {
        assert!(!h.contains("am9iompvynb3"), "job login leaked: {h}");
        assert!(
            !h.contains("sid=secret"),
            "cookie leaked to another host: {h}"
        );
    }
}
