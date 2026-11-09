//! P7-5: logins answer the server's 401 challenge: Basic, Digest (MD5, SHA-256) and NTLMv2
//! per connection. The mock server verifies each scheme independently. Local servers only.

use download_http::{CredentialProvider, HttpClient, HttpError, RequestAuth};
use download_testkit::auth::RequireAuth;
use download_testkit::{fixture, sha256_hex, Faults, MockServer};
use std::sync::atomic::Ordering;
use std::sync::Arc;

fn login(user: &str, pass: &str) -> CredentialProvider {
    let (u, p) = (user.to_string(), pass.to_string());
    Arc::new(move |host: &str| (host == "127.0.0.1").then(|| (u.clone(), p.clone())))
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
            Some(("dest_user".into(), "dest_pass".into()))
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

    let c = HttpClient::new().unwrap();
    c.set_credential_provider(Some(Arc::new(move |_host: &str| {
        Some(("u".into(), "p".into()))
    })));

    // A remote plain HTTP host without opt-in refuses basic auth
    let remote_auth =
        RequestAuth::new(Some("u"), Some("p")).with_header("Host", "remote.insecure.corp");
    let err = c
        .probe_with_auth(&srv.url, Some(&remote_auth))
        .await
        .unwrap_err();
    assert!(
        matches!(err, HttpError::HttpStatus { code: 401, .. }),
        "refused without opt-in: {err:?}"
    );

    // With explicit opt-in header, basic auth is permitted over plain HTTP
    let opt_in_auth = RequestAuth::new(Some("u"), Some("p"))
        .with_header("Host", "remote.insecure.corp")
        .with_header("X-DownloadForge-Allow-Insecure-Basic", "1");
    let probe_opted = c
        .probe_with_auth(&srv.url, Some(&opt_in_auth))
        .await
        .expect("opted-in succeeds");
    assert_eq!(probe_opted.total_bytes, Some(1024));
}
