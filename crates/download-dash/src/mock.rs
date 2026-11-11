use std::net::SocketAddr;
use std::sync::Arc;
use tokio::net::TcpListener;
use tokio::sync::oneshot;

pub struct MockDashServer {
    pub base_url: String,
    pub addr: SocketAddr,
    pub segment_requests: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    shutdown_tx: Option<oneshot::Sender<()>>,
}

impl MockDashServer {
    pub async fn start(
        mpd_xml: String,
        video_init: Vec<u8>,
        video_segments: Vec<Vec<u8>>,
        audio_init: Option<Vec<u8>>,
        audio_segments: Vec<Vec<u8>>,
    ) -> Self {
        Self::start_with_delay(
            mpd_xml,
            video_init,
            video_segments,
            audio_init,
            audio_segments,
            std::time::Duration::ZERO,
        )
        .await
    }

    /// Same, with `segment_delay` before every media segment (restart tests); counts segment
    /// requests in `segment_requests`.
    pub async fn start_with_retries(
        mpd_xml: String,
        video_init: Vec<u8>,
        video_segments: Vec<Vec<u8>>,
        audio_init: Option<Vec<u8>>,
        audio_segments: Vec<Vec<u8>>,
        fail_first_n_segments: usize,
    ) -> Self {
        Self::start_internal(
            mpd_xml,
            video_init,
            video_segments,
            audio_init,
            audio_segments,
            std::time::Duration::ZERO,
            fail_first_n_segments,
            None,
        )
        .await
    }

    /// Same, with optional `Retry-After` header on 503 errors (P10-0).
    pub async fn start_with_retry_after(
        mpd_xml: String,
        video_init: Vec<u8>,
        video_segments: Vec<Vec<u8>>,
        audio_init: Option<Vec<u8>>,
        audio_segments: Vec<Vec<u8>>,
        fail_first_n_segments: usize,
        retry_after: Option<String>,
    ) -> Self {
        Self::start_internal(
            mpd_xml,
            video_init,
            video_segments,
            audio_init,
            audio_segments,
            std::time::Duration::ZERO,
            fail_first_n_segments,
            retry_after,
        )
        .await
    }

    pub async fn start_with_delay(
        mpd_xml: String,
        video_init: Vec<u8>,
        video_segments: Vec<Vec<u8>>,
        audio_init: Option<Vec<u8>>,
        audio_segments: Vec<Vec<u8>>,
        segment_delay: std::time::Duration,
    ) -> Self {
        Self::start_internal(
            mpd_xml,
            video_init,
            video_segments,
            audio_init,
            audio_segments,
            segment_delay,
            0,
            None,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    async fn start_internal(
        mpd_xml: String,
        video_init: Vec<u8>,
        video_segments: Vec<Vec<u8>>,
        audio_init: Option<Vec<u8>>,
        audio_segments: Vec<Vec<u8>>,
        segment_delay: std::time::Duration,
        fail_first_n_segments: usize,
        retry_after: Option<String>,
    ) -> Self {
        let segment_requests = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let seg_counter = std::sync::Arc::clone(&segment_requests);
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let (shutdown_tx, mut shutdown_rx) = oneshot::channel();

        let mpd_xml = Arc::new(mpd_xml);
        let video_init = Arc::new(video_init);
        let video_segments = Arc::new(video_segments);
        let audio_init = Arc::new(audio_init);
        let audio_segments = Arc::new(audio_segments);
        let retry_after = Arc::new(retry_after);

        tokio::spawn(async move {
            loop {
                tokio::select! {
                    Ok((stream, _)) = listener.accept() => {
                        let xml = mpd_xml.clone();
                        let v_init = video_init.clone();
                        let v_segs = video_segments.clone();
                        let a_init = audio_init.clone();
                        let a_segs = audio_segments.clone();
                        let counter = std::sync::Arc::clone(&seg_counter);
                        let ra_opt = retry_after.clone();

                        tokio::spawn(async move {
                            use tokio::io::{AsyncReadExt, AsyncWriteExt};
                            let mut buf = [0u8; 4096];
                            let mut stream = stream;
                            let n = match stream.read(&mut buf).await {
                                Ok(n) if n > 0 => n,
                                _ => return,
                            };
                            let req = String::from_utf8_lossy(&buf[..n]);
                            let first_line = req.lines().next().unwrap_or("");
                            let parts: Vec<&str> = first_line.split_whitespace().collect();
                            if parts.len() < 2 {
                                return;
                            }
                            // Signed CDN URLs (Instagram) carry a query; routes match the path.
                            let path = parts[1].split('?').next().unwrap_or("");

                            if path == "/manifest.mpd" {
                                let body = xml.as_bytes();
                                let resp = format!(
                                    "HTTP/1.1 200 OK\r\nContent-Type: application/dash+xml\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                    body.len()
                                );
                                let _ = stream.write_all(resp.as_bytes()).await;
                                let _ = stream.write_all(body).await;
                            } else if path == "/video_init.mp4" {
                                let body = &*v_init;
                                let resp = format!(
                                    "HTTP/1.1 200 OK\r\nContent-Type: video/mp4\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                    body.len()
                                );
                                let _ = stream.write_all(resp.as_bytes()).await;
                                let _ = stream.write_all(body).await;
                            } else if path.starts_with("/video_seg_") {
                                // Extract index
                                let num_str = path.trim_start_matches("/video_seg_").trim_end_matches(".m4s");
                                if let Ok(idx) = num_str.parse::<usize>() {
                                    if idx < v_segs.len() {
                                        let attempt = counter.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                                        if attempt < fail_first_n_segments {
                                            let ra_hdr = if let Some(ref ra) = *ra_opt {
                                                format!("Retry-After: {ra}\r\n")
                                            } else {
                                                String::new()
                                            };
                                            let resp = format!(
                                                "HTTP/1.1 503 Service Unavailable\r\n{ra_hdr}Content-Length: 0\r\nConnection: close\r\n\r\n"
                                            );
                                            let _ = stream.write_all(resp.as_bytes()).await;
                                            return;
                                        }
                                        tokio::time::sleep(segment_delay).await;
                                        let body = &v_segs[idx];
                                        let resp = format!(
                                            "HTTP/1.1 200 OK\r\nContent-Type: video/iso.segment\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                            body.len()
                                        );
                                        let _ = stream.write_all(resp.as_bytes()).await;
                                        let _ = stream.write_all(body).await;
                                        return;
                                    }
                                }
                                let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nConnection: close\r\n\r\n").await;
                            } else if path == "/audio_init.mp4" {
                                if let Some(ref init) = *a_init {
                                    let resp = format!(
                                        "HTTP/1.1 200 OK\r\nContent-Type: audio/mp4\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                        init.len()
                                    );
                                    let _ = stream.write_all(resp.as_bytes()).await;
                                    let _ = stream.write_all(init).await;
                                } else {
                                    let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nConnection: close\r\n\r\n").await;
                                }
                            } else if path.starts_with("/audio_seg_") {
                                let num_str = path.trim_start_matches("/audio_seg_").trim_end_matches(".m4s");
                                if let Ok(idx) = num_str.parse::<usize>() {
                                    if idx < a_segs.len() {
                                        let attempt = counter.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                                        if attempt < fail_first_n_segments {
                                            let ra_hdr = if let Some(ref ra) = *ra_opt {
                                                format!("Retry-After: {ra}\r\n")
                                            } else {
                                                String::new()
                                            };
                                            let resp = format!(
                                                "HTTP/1.1 503 Service Unavailable\r\n{ra_hdr}Content-Length: 0\r\nConnection: close\r\n\r\n"
                                            );
                                            let _ = stream.write_all(resp.as_bytes()).await;
                                            return;
                                        }
                                        tokio::time::sleep(segment_delay).await;
                                        let body = &a_segs[idx];
                                        let resp = format!(
                                            "HTTP/1.1 200 OK\r\nContent-Type: audio/iso.segment\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                            body.len()
                                        );
                                        let _ = stream.write_all(resp.as_bytes()).await;
                                        let _ = stream.write_all(body).await;
                                        return;
                                    }
                                }
                                let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nConnection: close\r\n\r\n").await;
                            } else {
                                let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nConnection: close\r\n\r\n").await;
                            }
                        });
                    }
                    _ = &mut shutdown_rx => {
                        break;
                    }
                }
            }
        });

        Self {
            base_url: format!("http://127.0.0.1:{}", addr.port()),
            addr,
            segment_requests,
            shutdown_tx: Some(shutdown_tx),
        }
    }
}

impl Drop for MockDashServer {
    fn drop(&mut self) {
        if let Some(tx) = self.shutdown_tx.take() {
            let _ = tx.send(());
        }
    }
}
