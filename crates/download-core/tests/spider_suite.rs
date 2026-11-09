use download_core::spider::{Spider, SpiderConfig, SpiderError};
use download_http::HttpClient;
use std::sync::{Arc, Mutex};
use tokio::io::AsyncWriteExt;
use tokio::net::TcpListener;

/// A local fixture site. Every requested path is recorded, so a test can prove a URL was never
/// fetched (not just that it is missing from the result).
async fn start_mock_website() -> (
    String,
    Arc<Mutex<Vec<String>>>,
    tokio::sync::oneshot::Sender<()>,
) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let base_url = format!("http://127.0.0.1:{}", port);
    let (tx, mut rx) = tokio::sync::oneshot::channel();
    let requested = Arc::new(Mutex::new(Vec::new()));
    let log = requested.clone();

    tokio::spawn(async move {
        loop {
            tokio::select! {
                Ok((mut stream, _)) = listener.accept() => {
                    let log = log.clone();
                    tokio::spawn(async move {
                        use tokio::io::AsyncReadExt;
                        let mut buf = [0u8; 2048];
                        let n = stream.read(&mut buf).await.unwrap_or(0);
                        let req = String::from_utf8_lossy(&buf[..n]);
                        let first = req.lines().next().unwrap_or("");
                        let path = first.split_whitespace().nth(1).unwrap_or("/").to_string();
                        log.lock().unwrap().push(path.clone());

                        if path == "/download?id=5" {
                            // A file behind a link without an extension: 64 MiB, never HTML.
                            let size: usize = 64 << 20;
                            let head = format!(
                                "HTTP/1.1 200 OK\r\nContent-Type: application/zip\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                size
                            );
                            let _ = stream.write_all(head.as_bytes()).await;
                            let chunk = vec![0u8; 1 << 20];
                            for _ in 0..64 {
                                if stream.write_all(&chunk).await.is_err() {
                                    break;
                                }
                            }
                            return;
                        }
                        let (status, ctype, body) = match path.as_str() {
                            "/robots.txt" => ("200 OK", "text/plain", "User-agent: *\nDisallow: /secret/\n"),
                            "/" => (
                                "200 OK",
                                "text/html",
                                "<html><body><a href=\"/gallery.html\">Gallery</a><a href=\"/secret/\">Secret</a><a href=\"/secret/leak.zip\">Secret</a><img src=\"/logo.png\"></body></html>"
                            ),
                            "/gallery.html" => (
                                "200 OK",
                                "text/html; charset=utf-8",
                                "<html><body><a href=\"/files/archive.zip\">Archive</a><a href=\"/download?id=5\">Get</a><a href=\"http://other.com/bad.exe\">External</a></body></html>"
                            ),
                            _ => ("404 Not Found", "text/plain", "Not Found"),
                        };

                        let resp = format!(
                            "HTTP/1.1 {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                            status, ctype, body.len(), body
                        );
                        let _ = stream.write_all(resp.as_bytes()).await;
                    });
                }
                _ = &mut rx => break,
            }
        }
    });

    (base_url, requested, tx)
}

fn urls(files: &[download_core::spider::DiscoveredFile]) -> Vec<String> {
    let mut v: Vec<String> = files.iter().map(|f| f.url.clone()).collect();
    v.sort();
    v
}

#[tokio::test]
async fn test_spider_crawl_respects_depth_domain_and_robots() {
    let (base_url, requested, _shutdown) = start_mock_website().await;

    let config = SpiderConfig {
        start_url: base_url.clone(),
        max_depth: 2,
        same_domain_only: true,
        respect_robots_txt: true,
        max_pages: 10,
        max_files: 20,
        ..Default::default()
    };

    let client = Arc::new(HttpClient::new().unwrap());
    let spider = Spider::new(config, client);

    let files = spider.crawl().await.expect("crawling should succeed");
    // Exact set: robots.txt hides /secret/, same-domain hides other.com, and the extension-less
    // /download?id=5 is recognised as a file from its Content-Type.
    assert_eq!(
        urls(&files),
        vec![
            format!("{}/download?id=5", base_url),
            format!("{}/files/archive.zip", base_url),
            format!("{}/logo.png", base_url),
        ]
    );
    let dl = files.iter().find(|f| f.url.ends_with("id=5")).unwrap();
    assert_eq!(dl.file_type, "zip");
    let requested = requested.lock().unwrap().clone();
    assert!(
        !requested.iter().any(|p| p.starts_with("/secret")),
        "robots.txt-disallowed paths must never be requested: {requested:?}"
    );
}

// Review fix: `public_only` was ignored, so a public page could make the grabber fetch
// loopback/private addresses (A5.15).
#[tokio::test]
async fn public_only_blocks_a_loopback_site() {
    let (base_url, requested, _shutdown) = start_mock_website().await;
    let config = SpiderConfig {
        start_url: base_url,
        public_only: true,
        ..Default::default()
    };
    let spider = Spider::new(config, Arc::new(HttpClient::new().unwrap()));
    let res = spider.crawl().await;
    assert!(
        matches!(res, Err(SpiderError::PolicyBlocked(_))),
        "expected PolicyBlocked, got {res:?}"
    );
    assert!(requested.lock().unwrap().is_empty());
}

// Review fix: include patterns (the wizard's type filter) also filtered *pages*, so with a
// type filter the crawl never left the start page.
#[tokio::test]
async fn file_type_filter_still_follows_pages() {
    let (base_url, _requested, _shutdown) = start_mock_website().await;
    let config = SpiderConfig {
        start_url: base_url.clone(),
        max_depth: 2,
        file_types: vec!["zip".into()],
        ..Default::default()
    };
    let spider = Spider::new(config, Arc::new(HttpClient::new().unwrap()));
    let files = spider.crawl().await.unwrap();
    assert_eq!(
        urls(&files),
        vec![
            format!("{}/download?id=5", base_url),
            format!("{}/files/archive.zip", base_url),
        ]
    );
}

// Review fix: a link without a known extension was fetched as a page with `text()`, so a
// multi-GB file was read into memory. Non-HTML bodies are not read at all.
#[tokio::test]
async fn a_large_non_html_link_is_not_buffered() {
    let (base_url, _requested, _shutdown) = start_mock_website().await;
    let config = SpiderConfig {
        start_url: format!("{}/gallery.html", base_url),
        max_depth: 1,
        ..Default::default()
    };
    let spider = Spider::new(config, Arc::new(HttpClient::new().unwrap()));
    let t = std::time::Instant::now();
    let files = spider.crawl().await.unwrap();
    assert!(urls(&files).contains(&format!("{}/download?id=5", base_url)));
    assert!(
        t.elapsed() < std::time::Duration::from_secs(5),
        "the 64 MiB body must not be downloaded: {:?}",
        t.elapsed()
    );
}

// max_pages counts fetched pages only.
#[tokio::test]
async fn max_pages_limits_fetched_pages() {
    let (base_url, requested, _shutdown) = start_mock_website().await;
    let config = SpiderConfig {
        start_url: base_url.clone(),
        max_depth: 3,
        max_pages: 1,
        respect_robots_txt: false,
        ..Default::default()
    };
    let spider = Spider::new(config, Arc::new(HttpClient::new().unwrap()));
    let files = spider.crawl().await.unwrap();
    assert_eq!(
        urls(&files),
        vec![
            format!("{}/logo.png", base_url),
            format!("{}/secret/leak.zip", base_url)
        ]
    );
    assert_eq!(requested.lock().unwrap().clone(), vec!["/".to_string()]);
}
