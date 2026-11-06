use std::net::SocketAddr;
use std::sync::Arc;
use tokio::net::TcpListener;
use tokio::sync::oneshot;

pub struct MockDashServer {
    pub base_url: String,
    pub addr: SocketAddr,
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
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let (shutdown_tx, mut shutdown_rx) = oneshot::channel();

        let mpd_xml = Arc::new(mpd_xml);
        let video_init = Arc::new(video_init);
        let video_segments = Arc::new(video_segments);
        let audio_init = Arc::new(audio_init);
        let audio_segments = Arc::new(audio_segments);

        tokio::spawn(async move {
            loop {
                tokio::select! {
                    Ok((stream, _)) = listener.accept() => {
                        let xml = mpd_xml.clone();
                        let v_init = video_init.clone();
                        let v_segs = video_segments.clone();
                        let a_init = audio_init.clone();
                        let a_segs = audio_segments.clone();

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
                            let path = parts[1];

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
