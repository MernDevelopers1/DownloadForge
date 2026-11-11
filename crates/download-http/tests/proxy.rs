//! P7-4: HTTP downloads through HTTP and SOCKS5 proxies, bypass lists, runtime switching, and
//! the public-only rule when a proxy resolves names itself (A5.15). Local servers only.

use download_http::{HttpClient, ProxyConfig, RequestAuth};
use download_testkit::proxy::MockProxy;
use download_testkit::{fixture, Faults, MockServer};
use std::sync::atomic::Ordering;

fn manual(kind: &str, port: u16, login: Option<(&str, &str)>, bypass: &str) -> ProxyConfig {
    ProxyConfig::from_settings(
        "manual",
        kind,
        "127.0.0.1",
        port.into(),
        login.map(|l| l.0).unwrap_or(""),
        login.map(|l| l.1.to_string()),
        bypass,
    )
}

#[tokio::test]
async fn http_proxy_receives_absolute_requests_with_proxy_login() {
    let srv = MockServer::start(fixture(4096), Faults::default()).await;
    let proxy = MockProxy::http().await;
    let c = HttpClient::with_proxy(manual("http", proxy.port, Some(("pu", "p:w")), "")).unwrap();
    let info = c
        .probe(&srv.url)
        .await
        .expect("probe through the HTTP proxy");
    assert_eq!(info.total_bytes, Some(4096));

    let lines = proxy.stats.targets.lock().unwrap().clone();
    assert!(
        lines.iter().any(|l| l.contains(&srv.url)),
        "proxy did not see the request: {lines:?}"
    );
    // base64("pu:p:w")
    assert!(proxy
        .stats
        .proxy_auth
        .lock()
        .unwrap()
        .iter()
        .any(|a| a == "Basic cHU6cDp3"));
}

#[tokio::test]
async fn socks5_proxy_with_login_carries_the_download() {
    let srv = MockServer::start(fixture(8192), Faults::default()).await;
    let proxy = MockProxy::socks5(Some(("su", "sp"))).await;
    let c = HttpClient::with_proxy(manual("socks5", proxy.port, Some(("su", "sp")), "")).unwrap();
    let info = c.probe(&srv.url).await.expect("probe through SOCKS5");
    assert_eq!(info.total_bytes, Some(8192));
    let port = srv
        .url
        .split(':')
        .nth(2)
        .unwrap()
        .split('/')
        .next()
        .unwrap()
        .to_string();
    assert!(proxy
        .stats
        .targets
        .lock()
        .unwrap()
        .iter()
        .any(|t| t.ends_with(&format!(":{port}"))));

    let bad =
        HttpClient::with_proxy(manual("socks5", proxy.port, Some(("su", "wrong")), "")).unwrap();
    assert!(
        bad.probe(&srv.url).await.is_err(),
        "a rejected proxy login must fail"
    );
    assert!(proxy.stats.auth_failures.load(Ordering::SeqCst) >= 1);
}

#[tokio::test]
async fn bypass_list_connects_directly() {
    let srv = MockServer::start(fixture(1024), Faults::default()).await;
    let proxy = MockProxy::http().await;
    let c = HttpClient::with_proxy(manual("http", proxy.port, None, "127.0.0.1")).unwrap();
    c.probe(&srv.url).await.unwrap();
    assert_eq!(
        proxy.stats.connections.load(Ordering::SeqCst),
        0,
        "bypassed host went through the proxy"
    );
}

#[tokio::test]
async fn set_proxy_switches_every_clone_at_runtime() {
    let srv = MockServer::start(fixture(1024), Faults::default()).await;
    let proxy = MockProxy::http().await;
    let c = HttpClient::with_proxy(ProxyConfig::Direct).unwrap();
    let clone = c.clone();
    clone.probe(&srv.url).await.unwrap();
    assert_eq!(proxy.stats.connections.load(Ordering::SeqCst), 0);
    c.set_proxy(manual("http", proxy.port, None, "")).unwrap();
    clone.probe(&srv.url).await.unwrap();
    assert!(
        proxy.stats.connections.load(Ordering::SeqCst) >= 1,
        "clone kept the old client"
    );
    c.set_proxy(ProxyConfig::Direct).unwrap();
    let before = proxy.stats.connections.load(Ordering::SeqCst);
    clone.probe(&srv.url).await.unwrap();
    assert_eq!(proxy.stats.connections.load(Ordering::SeqCst), before);
}

/// A browser link (public_only) to a name that resolves to this machine must not reach it
/// through a proxy that would resolve the name itself.
#[tokio::test]
async fn public_only_names_are_checked_before_going_through_a_proxy() {
    let srv = MockServer::start(fixture(1024), Faults::default()).await;
    let port = srv
        .url
        .split(':')
        .nth(2)
        .unwrap()
        .split('/')
        .next()
        .unwrap()
        .to_string();
    // A name that resolves to a loopback/private address here (Ubuntu maps the host name to
    // 127.0.1.1 and ip6-localhost to ::1); skip on systems without one.
    let host = std::fs::read_to_string("/etc/hostname")
        .unwrap_or_default()
        .trim()
        .to_string();
    let mut name = None;
    for cand in [host.as_str(), "ip6-localhost", "localhost.localdomain"] {
        if cand.is_empty() {
            continue;
        }
        if let Ok(mut addrs) = tokio::net::lookup_host((cand, 80)).await {
            if addrs.any(|a| !download_http::policy::is_public_ip(a.ip())) {
                name = Some(cand.to_string());
                break;
            }
        }
    }
    let Some(name) = name else {
        eprintln!("no local name resolving to a private address; skipping");
        return;
    };
    let proxy = MockProxy::socks5(None).await;
    let c = HttpClient::with_proxy(manual("socks5", proxy.port, None, "")).unwrap();
    let auth = RequestAuth {
        public_only: true,
        ..Default::default()
    };
    let url = format!("http://{name}:{port}/files/fixture.bin");
    let err = c.probe_with_auth(&url, Some(&auth)).await.unwrap_err();
    assert!(
        err.to_string().to_lowercase().contains("private") || err.to_string().contains("Blocked"),
        "{err}"
    );
    assert_eq!(
        proxy.stats.connections.load(Ordering::SeqCst),
        0,
        "the proxy was asked to fetch it"
    );
}

#[tokio::test]
async fn mock_proxy_map_host_routes_custom_hostname_to_upstream() {
    let srv = MockServer::start(fixture(4096), Faults::default()).await;
    let srv_port: u16 = srv
        .url
        .split(':')
        .nth(2)
        .unwrap()
        .split('/')
        .next()
        .unwrap()
        .parse()
        .unwrap();
    let srv_addr = std::net::SocketAddr::new(
        std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST),
        srv_port,
    );

    let proxy = MockProxy::http().await;
    // Map custom non-resolvable host to the mock server's port
    proxy.map_host("downloadforge-custom-upstream.test", srv_addr);

    let c = HttpClient::with_proxy(manual("http", proxy.port, None, "")).unwrap();
    // Default port 80: if unmapped, proxy falls back to 127.0.0.1:80 where nothing is listening!
    let url = "http://downloadforge-custom-upstream.test/files/fixture.bin";
    let info = c.probe(url).await.expect("proxy forwards mapped host");
    assert_eq!(info.total_bytes, Some(4096));

    let targets = proxy.stats.targets.lock().unwrap().clone();
    assert!(
        targets
            .iter()
            .any(|t| t.contains("downloadforge-custom-upstream.test")),
        "targets did not contain custom mapped host: {targets:?}"
    );
}
