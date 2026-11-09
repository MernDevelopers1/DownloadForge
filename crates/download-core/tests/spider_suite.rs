use download_core::spider::{Spider, SpiderConfig};
use download_http::HttpClient;
use std::sync::Arc;
use tokio::io::AsyncWriteExt;
use tokio::net::TcpListener;

async fn start_mock_website() -> (String, tokio::sync::oneshot::Sender<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let base_url = format!("http://127.0.0.1:{}", port);
    let (tx, mut rx) = tokio::sync::oneshot::channel();

    tokio::spawn(async move {
        loop {
            tokio::select! {
                Ok((mut stream, _)) = listener.accept() => {
                    tokio::spawn(async move {
                        use tokio::io::AsyncReadExt;
                        let mut buf = [0u8; 2048];
                        let n = stream.read(&mut buf).await.unwrap_or(0);
                        let req = String::from_utf8_lossy(&buf[..n]);
                        let first = req.lines().next().unwrap_or("");
                        let path = first.split_whitespace().nth(1).unwrap_or("/");

                        let (status, ctype, body) = match path {
                            "/robots.txt" => ("200 OK", "text/plain", "User-agent: *\nDisallow: /secret/\n"),
                            "/" => (
                                "200 OK",
                                "text/html",
                                "<html><body><a href=\"/gallery.html\">Gallery</a><a href=\"/secret/leak.zip\">Secret</a><img src=\"/logo.png\"></body></html>"
                            ),
                            "/gallery.html" => (
                                "200 OK",
                                "text/html",
                                "<html><body><a href=\"/files/archive.zip\">Archive</a><a href=\"http://other.com/bad.exe\">External</a></body></html>"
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

    (base_url, tx)
}

#[tokio::test]
async fn test_spider_crawl_respects_depth_domain_and_robots() {
    let (base_url, _shutdown) = start_mock_website().await;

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
    let urls: Vec<String> = files.iter().map(|f| f.url.clone()).collect();

    // /logo.png was found on the start page
    assert!(urls.contains(&format!("{}/logo.png", base_url)));
    // /files/archive.zip was found on /gallery.html (depth 1)
    assert!(urls.contains(&format!("{}/files/archive.zip", base_url)));
    // /secret/leak.zip is blocked by robots.txt
    assert!(!urls.contains(&format!("{}/secret/leak.zip", base_url)));
    // http://other.com/bad.exe is blocked by same_domain_only
    assert!(!urls.contains(&"http://other.com/bad.exe".to_string()));
}
