use download_core::DownloadEngine;
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

#[tokio::test]
async fn test_e2e_multi_connection_download() {
    // 1. Create a 2 MB test payload with pseudo-random byte patterns
    let payload_size = 2 * 1024 * 1024; // 2MB
    let mut original_data = Vec::with_capacity(payload_size);
    for i in 0..payload_size {
        original_data.push(((i * 31 + 7) % 256) as u8);
    }
    let data_arc = Arc::new(original_data);

    // 2. Start a mock HTTP server on 127.0.0.1 supporting HEAD and Range GET
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let server_url = format!("http://127.0.0.1:{}/testfile.bin", port);

    let server_data = Arc::clone(&data_arc);
    let server_handle = tokio::spawn(async move {
        loop {
            let (mut socket, _) = match listener.accept().await {
                Ok(conn) => conn,
                Err(_) => break,
            };

            let s_data = Arc::clone(&server_data);
            tokio::spawn(async move {
                let mut buf = [0u8; 2048];
                let n = socket.read(&mut buf).await.unwrap_or(0);
                if n == 0 {
                    return;
                }
                let req_str = String::from_utf8_lossy(&buf[..n]);

                if req_str.starts_with("HEAD") {
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nETag: \"test-v1\"\r\nConnection: close\r\n\r\n",
                        s_data.len()
                    );
                    let _ = socket.write_all(resp.as_bytes()).await;
                } else if req_str.starts_with("GET") {
                    // Extract Range header: Range: bytes=start-end
                    let mut start = 0usize;
                    let mut end = s_data.len() - 1;

                    for line in req_str.lines() {
                        if line.to_ascii_lowercase().starts_with("range: bytes=") {
                            let range_part = &line[13..].trim();
                            let parts: Vec<&str> = range_part.split('-').collect();
                            if let Ok(s) = parts[0].parse::<usize>() {
                                start = s;
                            }
                            if parts.len() > 1 && !parts[1].is_empty() {
                                if let Ok(e) = parts[1].parse::<usize>() {
                                    end = e.min(s_data.len() - 1);
                                }
                            }
                        }
                    }

                    let slice = &s_data[start..=end];
                    let header = format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {}-{}/{}\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n",
                        start, end, s_data.len(), slice.len()
                    );
                    let _ = socket.write_all(header.as_bytes()).await;
                    let _ = socket.write_all(slice).await;
                }
            });
        }
    });

    // 3. Configure DownloadEngine with temporary directories
    let temp_dir = std::env::temp_dir().join(format!("df_e2e_{}", std::process::id()));
    let parts_dir = temp_dir.join("parts");
    let dest_dir = temp_dir.join("downloads");

    let engine = DownloadEngine::new(&parts_dir).unwrap();

    // 4. Prepare job with 4 initial connections
    let job = engine
        .prepare_job(
            "job_e2e_001",
            &server_url,
            "downloaded.bin",
            dest_dir.clone(),
            4,
        )
        .await
        .unwrap();

    assert_eq!(job.total_bytes, Some(payload_size as u64));
    assert_eq!(job.chunker.segments.len(), 4);

    // 5. Execute download with cancellation token and progress monitoring
    let cancel_token = CancellationToken::new();
    let (tx, mut rx) = mpsc::channel(100);

    let progress_drain = tokio::spawn(async move {
        let mut final_event = None;
        while let Some(evt) = rx.recv().await {
            final_event = Some(evt);
        }
        final_event
    });

    let downloaded_path = engine
        .start_download(&job.id, cancel_token, tx)
        .await
        .expect("Download should succeed");

    let final_evt = progress_drain.await.unwrap();
    assert!(final_evt.is_some());
    let final_evt = final_evt.unwrap();
    assert_eq!(final_evt.percent, 100.0);

    // 6. Verify assembled file matches the original data byte-for-byte!
    let downloaded_data = tokio::fs::read(&downloaded_path).await.unwrap();
    assert_eq!(downloaded_data.len(), payload_size);
    assert_eq!(&downloaded_data[..], &data_arc[..]);

    // 7. Clean up
    server_handle.abort();
    let _ = tokio::fs::remove_dir_all(&temp_dir).await;
}
