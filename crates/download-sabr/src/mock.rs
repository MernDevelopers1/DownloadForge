//! Mock SABR server for testing YouTube SABR protocol and UMP framing offline.

use crate::protos::*;
use crate::ump::{write_varint, UmpPartId};
use prost::Message;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use tokio::net::TcpListener;

#[derive(Default)]
pub struct MockSabrOptions {
    /// If true, the server returns HTTP 403 Forbidden.
    pub return_http_forbidden: bool,
    /// If true, the server returns a SABR error UMP frame (SESSION_EXPIRED).
    pub return_sabr_error: bool,
    /// Video track chunks to stream (itag 137). If empty, audio-only.
    pub video_chunks: Vec<Vec<u8>>,
    /// Audio track chunks to stream (itag 140).
    pub audio_chunks: Vec<Vec<u8>>,
    /// Like YouTube without a PO token: answer every request with only a
    /// StreamProtectionStatus (attestation required) part and no media.
    pub no_media: bool,
}

pub struct MockSabrServer {
    pub base_url: String,
    pub request_count: Arc<AtomicUsize>,
    _shutdown: tokio::sync::oneshot::Sender<()>,
}

fn encode_ump_frame(part_id: UmpPartId, payload: &[u8]) -> Vec<u8> {
    let mut frame = Vec::new();
    write_varint(part_id as u32, &mut frame);
    write_varint(payload.len() as u32, &mut frame);
    frame.extend_from_slice(payload);
    frame
}

impl MockSabrServer {
    pub async fn start(opts: MockSabrOptions) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let base_url = format!("http://127.0.0.1:{}/videoplayback?sabr=1", port);
        let request_count = Arc::new(AtomicUsize::new(0));
        let count_clone = Arc::clone(&request_count);
        let (shutdown_tx, mut shutdown_rx) = tokio::sync::oneshot::channel::<()>();

        let opts = Arc::new(opts);

        tokio::spawn(async move {
            loop {
                tokio::select! {
                    _ = &mut shutdown_rx => break,
                    accept_res = listener.accept() => {
                        let (mut stream, _) = match accept_res {
                            Ok(pair) => pair,
                            Err(_) => break,
                        };
                        let counter = Arc::clone(&count_clone);
                        let opts = Arc::clone(&opts);

                        tokio::spawn(async move {
                            use tokio::io::{AsyncReadExt, AsyncWriteExt};
                            let mut buf = vec![0u8; 8192];
                            let n = match stream.read(&mut buf).await {
                                Ok(n) if n > 0 => n,
                                _ => return,
                            };
                            counter.fetch_add(1, Ordering::SeqCst);

                            // Check HTTP request line
                            let req = String::from_utf8_lossy(&buf[..n]);
                            if !req.starts_with("POST ") {
                                let resp = "HTTP/1.1 405 Method Not Allowed\r\nContent-Length: 0\r\n\r\n";
                                let _ = stream.write_all(resp.as_bytes()).await;
                                return;
                            }

                            if opts.return_http_forbidden {
                                let resp = "HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\n\r\n";
                                let _ = stream.write_all(resp.as_bytes()).await;
                                return;
                            }

                            if opts.return_sabr_error {
                                let err = SabrError {
                                    r#type: Some("SESSION_EXPIRED".to_string()),
                                    code: Some(403),
                                };
                                let mut err_buf = Vec::new();
                                err.encode(&mut err_buf).unwrap();
                                let ump_payload = encode_ump_frame(UmpPartId::SabrError, &err_buf);

                                let header = format!(
                                    "HTTP/1.1 200 OK\r\nContent-Type: application/vnd.yt-ump\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                    ump_payload.len()
                                );
                                let _ = stream.write_all(header.as_bytes()).await;
                                let _ = stream.write_all(&ump_payload).await;
                                return;
                            }

                            if opts.no_media {
                                let mut b = Vec::new();
                                StreamProtectionStatus { status: Some(3) }.encode(&mut b).unwrap();
                                let ump_payload = encode_ump_frame(UmpPartId::StreamProtectionStatus, &b);
                                let header = format!(
                                    "HTTP/1.1 200 OK\r\nContent-Type: application/vnd.yt-ump\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                    ump_payload.len()
                                );
                                let _ = stream.write_all(header.as_bytes()).await;
                                let _ = stream.write_all(&ump_payload).await;
                                return;
                            }

                            // Build successful UMP response stream
                            let mut response_body = Vec::new();

                            // 1. FormatInitializationMetadata for audio (itag 140)
                            let audio_meta = FormatInitializationMetadata {
                                video_id: Some("dQw4w9WgXcQ".to_string()),
                                format_id: Some(FormatId {
                                    itag: Some(140),
                                    last_modified: None,
                                    xtags: None,
                                }),
                                end_time_ms: Some(10000),
                                end_segment_num: Some(opts.audio_chunks.len().max(1) as i64),
                                mime_type: Some("audio/mp4".to_string()),
                                end_time_ticks: None,
                                end_time_timescale: None,
                            };
                            let mut meta_buf = Vec::new();
                            audio_meta.encode(&mut meta_buf).unwrap();
                            response_body.extend_from_slice(&encode_ump_frame(
                                UmpPartId::FormatInitializationMetadata,
                                &meta_buf,
                            ));

                            // 2. Audio chunks
                            for (idx, chunk) in opts.audio_chunks.iter().enumerate() {
                                let seg_num = (idx + 1) as i32;
                                let header_id = (100 + idx) as u32;

                                // MediaHeader
                                let media_header = MediaHeader {
                                    header_id: Some(header_id),
                                    video_id: Some("dQw4w9WgXcQ".to_string()),
                                    itag: Some(140),
                                    lmt: None,
                                    xtags: None,
                                    segment_byte_range_start: None,
                                    is_initialization_segment: Some(false),
                                    segment_num: Some(seg_num),
                                    bitrate_bps: None,
                                    start_ms: Some((idx * 1000) as i64),
                                    duration_ms: Some(1000),
                                    format_id: None,
                                    segment_length_bytes: Some(chunk.len() as i64),
                                };
                                let mut h_buf = Vec::new();
                                media_header.encode(&mut h_buf).unwrap();
                                response_body.extend_from_slice(&encode_ump_frame(
                                    UmpPartId::MediaHeader,
                                    &h_buf,
                                ));

                                // Media
                                let mut media_payload = vec![header_id as u8];
                                media_payload.extend_from_slice(chunk);
                                response_body.extend_from_slice(&encode_ump_frame(
                                    UmpPartId::Media,
                                    &media_payload,
                                ));

                                // MediaEnd
                                let end_payload = vec![header_id as u8];
                                response_body.extend_from_slice(&encode_ump_frame(
                                    UmpPartId::MediaEnd,
                                    &end_payload,
                                ));
                            }

                            // 3. If video chunks provided, do the same for video (itag 137)
                            if !opts.video_chunks.is_empty() {
                                let video_meta = FormatInitializationMetadata {
                                    video_id: Some("dQw4w9WgXcQ".to_string()),
                                    format_id: Some(FormatId {
                                        itag: Some(137),
                                        last_modified: None,
                                        xtags: None,
                                    }),
                                    end_time_ms: Some(10000),
                                    end_segment_num: Some(opts.video_chunks.len() as i64),
                                    mime_type: Some("video/mp4".to_string()),
                                    end_time_ticks: None,
                                    end_time_timescale: None,
                                };
                                let mut v_meta_buf = Vec::new();
                                video_meta.encode(&mut v_meta_buf).unwrap();
                                response_body.extend_from_slice(&encode_ump_frame(
                                    UmpPartId::FormatInitializationMetadata,
                                    &v_meta_buf,
                                ));

                                for (idx, chunk) in opts.video_chunks.iter().enumerate() {
                                    let seg_num = (idx + 1) as i32;
                                    let header_id = (200 + idx) as u32;

                                    let media_header = MediaHeader {
                                        header_id: Some(header_id),
                                        video_id: Some("dQw4w9WgXcQ".to_string()),
                                        itag: Some(137),
                                        lmt: None,
                                        xtags: None,
                                        segment_byte_range_start: None,
                                        is_initialization_segment: Some(false),
                                        segment_num: Some(seg_num),
                                        bitrate_bps: None,
                                        start_ms: Some((idx * 1000) as i64),
                                        duration_ms: Some(1000),
                                        format_id: None,
                                        segment_length_bytes: Some(chunk.len() as i64),
                                    };
                                    let mut vh_buf = Vec::new();
                                    media_header.encode(&mut vh_buf).unwrap();
                                    response_body.extend_from_slice(&encode_ump_frame(
                                        UmpPartId::MediaHeader,
                                        &vh_buf,
                                    ));

                                    let mut media_payload = vec![header_id as u8];
                                    media_payload.extend_from_slice(chunk);
                                    response_body.extend_from_slice(&encode_ump_frame(
                                        UmpPartId::Media,
                                        &media_payload,
                                    ));

                                    let end_payload = vec![header_id as u8];
                                    response_body.extend_from_slice(&encode_ump_frame(
                                        UmpPartId::MediaEnd,
                                        &end_payload,
                                    ));
                                }
                            }

                            let header = format!(
                                "HTTP/1.1 200 OK\r\nContent-Type: application/vnd.yt-ump\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                response_body.len()
                            );
                            let _ = stream.write_all(header.as_bytes()).await;
                            let _ = stream.write_all(&response_body).await;
                        });
                    }
                }
            }
        });

        Self {
            base_url,
            request_count,
            _shutdown: shutdown_tx,
        }
    }
}
