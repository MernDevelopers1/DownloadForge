use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use tokio::net::TcpListener;

/// Mock HLS test server with master, media playlist, AES-128 encryption, byte ranges, and EXT-X-MAP.
pub struct MockHlsServer {
    pub base_url: String,
    pub segment_requests: Arc<AtomicUsize>,
    _shutdown: tokio::sync::oneshot::Sender<()>,
}

impl MockHlsServer {
    pub async fn start(
        segments: Vec<Vec<u8>>,
        key: Option<[u8; 16]>,
        use_byte_ranges: bool,
        init_map: Option<Vec<u8>>,
    ) -> Self {
        Self::start_with_delay(
            segments,
            key,
            use_byte_ranges,
            init_map,
            std::time::Duration::ZERO,
        )
        .await
    }

    /// Same, with `segment_delay` before every media segment (restart/pause tests).
    pub async fn start_with_delay(
        segments: Vec<Vec<u8>>,
        key: Option<[u8; 16]>,
        use_byte_ranges: bool,
        init_map: Option<Vec<u8>>,
        segment_delay: std::time::Duration,
    ) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let base_url = format!("http://127.0.0.1:{}", port);

        let (shutdown_tx, mut shutdown_rx) = tokio::sync::oneshot::channel::<()>();
        let segment_requests = Arc::new(AtomicUsize::new(0));
        let requests_counter = Arc::clone(&segment_requests);

        let segments = Arc::new(segments);
        let init_map = Arc::new(init_map);

        tokio::spawn(async move {
            loop {
                tokio::select! {
                    _ = &mut shutdown_rx => break,
                    accept_res = listener.accept() => {
                        let (mut stream, _) = match accept_res {
                            Ok(pair) => pair,
                            Err(_) => break,
                        };
                        let segs = Arc::clone(&segments);
                        let init_data = Arc::clone(&init_map);
                        let counter = Arc::clone(&requests_counter);
                        let base = format!("http://127.0.0.1:{}", port);

                        tokio::spawn(async move {
                            use tokio::io::{AsyncReadExt, AsyncWriteExt};
                            let mut buf = vec![0u8; 4096];
                            let n = match stream.read(&mut buf).await {
                                Ok(n) if n > 0 => n,
                                _ => return,
                            };
                            let req = String::from_utf8_lossy(&buf[..n]);
                            let first_line = req.lines().next().unwrap_or("");
                            let parts: Vec<&str> = first_line.split_whitespace().collect();
                            if parts.len() < 2 { return; }
                            let path = parts[1];

                            let mut range_header = None;
                            for line in req.lines() {
                                if line.to_lowercase().starts_with("range: bytes=") {
                                    range_header = Some(line["range: bytes=".len()..].trim().to_string());
                                }
                            }

                            if path == "/master.m3u8" {
                                let body = format!(
                                    "#EXTM3U\n\
                                     #EXT-X-STREAM-INF:BANDWIDTH=1000000,RESOLUTION=1280x720\n\
                                     {}/media.m3u8\n",
                                    base
                                );
                                let resp = format!(
                                    "HTTP/1.1 200 OK\r\nContent-Type: application/vnd.apple.mpegurl\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                                    body.len(), body
                                );
                                let _ = stream.write_all(resp.as_bytes()).await;
                            } else if path == "/media.m3u8" {
                                let mut body = String::from("#EXTM3U\n#EXT-X-VERSION:4\n#EXT-X-TARGETDURATION:10\n");
                                if init_data.is_some() {
                                    body.push_str(&format!("#EXT-X-MAP:URI=\"{}/init.mp4\"\n", base));
                                }
                                if key.is_some() {
                                    body.push_str(&format!(
                                        "#EXT-X-KEY:METHOD=AES-128,URI=\"{}/enc.key\",IV=0x00000000000000000000000000000001\n",
                                        base
                                    ));
                                }

                                if use_byte_ranges {
                                    let mut offset = 0;
                                    for seg in segs.iter() {
                                        body.push_str(&format!(
                                            "#EXTINF:2.0,\n#EXT-X-BYTERANGE:{}@{}\n{}/all_segments.bin\n",
                                            seg.len(), offset, base
                                        ));
                                        offset += seg.len();
                                    }
                                } else {
                                    for (i, _) in segs.iter().enumerate() {
                                        body.push_str(&format!(
                                            "#EXTINF:2.0,\n{}/seg_{}.ts\n",
                                            base, i
                                        ));
                                    }
                                }
                                body.push_str("#EXT-X-ENDLIST\n");

                                let resp = format!(
                                    "HTTP/1.1 200 OK\r\nContent-Type: application/vnd.apple.mpegurl\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                                    body.len(), body
                                );
                                let _ = stream.write_all(resp.as_bytes()).await;
                            } else if path == "/enc.key" {
                                if let Some(k) = key {
                                    let resp = "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: 16\r\nConnection: close\r\n\r\n";
                                    let _ = stream.write_all(resp.as_bytes()).await;
                                    let _ = stream.write_all(&k).await;
                                } else {
                                    let resp = "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n";
                                    let _ = stream.write_all(resp.as_bytes()).await;
                                }
                            } else if path == "/init.mp4" {
                                if let Some(ref init) = *init_data {
                                    let resp = format!(
                                        "HTTP/1.1 200 OK\r\nContent-Type: video/mp4\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                        init.len()
                                    );
                                    let _ = stream.write_all(resp.as_bytes()).await;
                                    let _ = stream.write_all(init).await;
                                } else {
                                    let resp = "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n";
                                    let _ = stream.write_all(resp.as_bytes()).await;
                                }
                            } else if path == "/all_segments.bin" {
                                counter.fetch_add(1, Ordering::SeqCst);
                                let mut all_bytes = Vec::new();
                                for seg in segs.iter() {
                                    all_bytes.extend_from_slice(seg);
                                }
                                if let Some(range) = range_header {
                                    let parts: Vec<&str> = range.split('-').collect();
                                    let start: usize = parts[0].parse().unwrap_or(0);
                                    let end: usize = parts.get(1).and_then(|s| s.parse().ok()).unwrap_or(all_bytes.len() - 1);
                                    let end = end.min(all_bytes.len() - 1);
                                    let slice = &all_bytes[start..=end];
                                    let resp = format!(
                                        "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {}-{}/{}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                        start, end, all_bytes.len(), slice.len()
                                    );
                                    let _ = stream.write_all(resp.as_bytes()).await;
                                    let _ = stream.write_all(slice).await;
                                } else {
                                    let resp = format!(
                                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                        all_bytes.len()
                                    );
                                    let _ = stream.write_all(resp.as_bytes()).await;
                                    let _ = stream.write_all(&all_bytes).await;
                                }
                            } else if path.starts_with("/seg_") && path.ends_with(".ts") {
                                counter.fetch_add(1, Ordering::SeqCst);
                                let index_str = &path["/seg_".len()..path.len() - 3];
                                if let Ok(idx) = index_str.parse::<usize>() {
                                    if idx < segs.len() {
                                        let seg_data = &segs[idx];
                                        if !segment_delay.is_zero() {
                                            tokio::time::sleep(segment_delay).await;
                                        }
                                        let resp = format!(
                                            "HTTP/1.1 200 OK\r\nContent-Type: video/MP2T\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                            seg_data.len()
                                        );
                                        let _ = stream.write_all(resp.as_bytes()).await;
                                        let _ = stream.write_all(seg_data).await;
                                        return;
                                    }
                                }
                                let resp = "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n";
                                let _ = stream.write_all(resp.as_bytes()).await;
                            } else {
                                let resp = "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n";
                                let _ = stream.write_all(resp.as_bytes()).await;
                            }
                        });
                    }
                }
            }
        });

        Self {
            base_url,
            segment_requests,
            _shutdown: shutdown_tx,
        }
    }
}
