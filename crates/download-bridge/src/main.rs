//! DownloadForge Native Messaging Bridge Host
//! Secure, high-speed stdio bridge connecting Chrome/Firefox extensions to the native download engine.

pub mod framing;
pub mod protocol;

use download_core::engine::DownloadEngine;
use download_core::muxer::mux_video_and_audio;
use download_files::sanitize_filename;
use download_storage::Storage;
use framing::{read_frame, write_frame};
use protocol::{validate_url, NativeRequest, NativeResponse};
use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
use tokio::io::{stdin, stdout, AsyncWriteExt};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

fn get_default_download_dir() -> PathBuf {
    if let Ok(home) = std::env::var("HOME") {
        let downloads = PathBuf::from(home).join("Downloads");
        if downloads.exists() {
            return downloads;
        }
    }
    std::env::temp_dir()
}

fn get_parts_dir() -> PathBuf {
    if let Ok(home) = std::env::var("HOME") {
        PathBuf::from(home).join(".downloadforge").join("parts")
    } else {
        std::env::temp_dir().join("downloadforge").join("parts")
    }
}

/// Dispatches an interactive desktop notification using notify-send with click-to-open action.
/// When the user clicks the notification or action button, it brings DownloadForge to the front.
fn send_desktop_notification(title: &str, message: &str) {
    let title_owned = title.to_string();
    let msg_owned = message.to_string();

    tokio::spawn(async move {
        let mut cmd = tokio::process::Command::new("notify-send");
        cmd.arg("-a")
            .arg("DownloadForge")
            .arg("-i")
            .arg("downloadforge")
            .arg("-A")
            .arg("open=Open DownloadForge")
            .arg(&title_owned)
            .arg(&msg_owned)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null());

        if let Ok(child) = cmd.spawn() {
            if let Ok(output) = child.wait_with_output().await {
                let action = String::from_utf8_lossy(&output.stdout).trim().to_string();
                if action == "open" || action == "default" || !action.is_empty() {
                    eprintln!("[DownloadForge Bridge] Notification clicked ({}), focusing DownloadForge...", action);
                    let socket_path = "/tmp/downloadforge.sock";
                    let mut sent = false;
                    if let Ok(mut stream) = tokio::net::UnixStream::connect(socket_path).await {
                        let req = serde_json::json!({ "action": "show_window" });
                        if let Ok(bytes) = serde_json::to_vec(&req) {
                            if stream.write_all(&bytes).await.is_ok() {
                                let _ = stream.shutdown().await;
                                sent = true;
                            }
                        }
                    }
                    if !sent {
                        // If GUI is not running, spawn it
                        let _ = std::process::Command::new("downloadforge").spawn();
                    }
                }
            }
        } else {
            // Fallback to standard spawn
            let _ = Command::new("notify-send")
                .arg("-a")
                .arg("DownloadForge")
                .arg("-i")
                .arg("downloadforge")
                .arg(&title_owned)
                .arg(&msg_owned)
                .spawn();
        }
    });
}

#[tokio::main]
async fn main() {
    // Crucial rule: All diagnostic logging MUST go to stderr to protect stdout framing
    eprintln!("[DownloadForge Bridge] Starting native host IPC session...");

    let parts_dir = get_parts_dir();
    let download_dir = get_default_download_dir();

    // Ensure storage db exists in ~/.downloadforge/
    let db_dir = parts_dir.parent().unwrap_or(&parts_dir);
    let _ = std::fs::create_dir_all(db_dir);
    let db_path = db_dir.join("downloads.db");
    let _storage = Storage::open(&db_path).ok();

    let engine = match DownloadEngine::new(&parts_dir) {
        Ok(e) => Arc::new(e),
        Err(err) => {
            eprintln!("[DownloadForge Bridge] Failed to initialize engine: {}", err);
            let err_resp = NativeResponse::error(format!("Engine initialization failed: {}", err));
            let payload = serde_json::to_vec(&err_resp).unwrap();
            let _ = write_frame(&mut stdout(), &payload).await;
            return;
        }
    };

    let mut in_stream = stdin();
    let mut out_stream = stdout();

    loop {
        match read_frame(&mut in_stream).await {
            Ok(Some(raw_bytes)) => {
                let resp = match serde_json::from_slice::<NativeRequest>(&raw_bytes) {
                    Ok(NativeRequest::Ping) => {
                        eprintln!("[DownloadForge Bridge] Received ping");
                        NativeResponse::success_ping()
                    }
                    Ok(NativeRequest::Download {
                        url,
                        filename,
                        referer: _,
                        request_headers: _,
                        start_now,
                        output_format: _,
                        audio_url,
                        youtube_format,
                        sabr,
                    }) => {
                        eprintln!("[DownloadForge Bridge] Received download request for: {}", url);
                        
                        // Check if URL is an adaptive SABR streaming URL
                        let is_sabr = sabr.is_some() || url.contains("googlevideo.com/videoplayback");
                        let is_page_url = url.contains("youtube.com/watch") || url.contains("youtube.com/shorts");

                        if is_page_url && !is_sabr {
                            // If the browser sent the page URL instead of stream URL
                            NativeResponse::error("Please wait a moment for the video stream to load, then select a format.")
                        } else if let Err(e) = validate_url(&url) {
                            NativeResponse::error(e)
                        } else {
                            let job_id = Uuid::new_v4().to_string();
                            let clean_name = match filename {
                                Some(ref name) if !name.is_empty() => sanitize_filename(name),
                                _ => {
                                    let derived = url.split('?').next().unwrap_or(&url);
                                    let candidate = derived.rsplit('/').next().unwrap_or("video.mp4");
                                    sanitize_filename(candidate)
                                }
                            };

                            let connections = 8; // Default 8 high-performance connections

                            // Check if the DownloadForge desktop GUI is running via local IPC socket
                            let socket_path = "/tmp/downloadforge.sock";
                            let mut forwarded_to_gui = false;

                            if std::path::Path::new(socket_path).exists() {
                                if let Ok(mut stream) = tokio::net::UnixStream::connect(socket_path).await {
                                    let ipc_msg = serde_json::json!({
                                        "action": "download",
                                        "url": url,
                                        "filename": clean_name,
                                        "audio_url": audio_url,
                                        "category": "Video"
                                    });
                                    if let Ok(payload) = serde_json::to_vec(&ipc_msg) {
                                        if stream.write_all(&payload).await.is_ok() {
                                            let _ = stream.shutdown().await;
                                            eprintln!("[DownloadForge Bridge] Successfully forwarded job to running GUI window via IPC");
                                            forwarded_to_gui = true;
                                        }
                                    }
                                }
                            }

                            if forwarded_to_gui {
                                send_desktop_notification(
                                    "DownloadForge",
                                    &format!("Sent to DownloadForge:\n{}", clean_name),
                                );
                                NativeResponse::success_download(job_id, clean_name)
                            } else if let Some(audio_stream_url) = audio_url {
                                // Fallback: paired video + audio stream downloaded via bridge process
                                eprintln!("[DownloadForge Bridge] Handling adaptive video + separate audio stream in bridge...");
                                send_desktop_notification(
                                    "DownloadForge",
                                    &format!("Starting video download: {}\nFormat: {}", clean_name, youtube_format.unwrap_or_else(|| "Adaptive".to_string())),
                                );

                                let eng = Arc::clone(&engine);
                                let dl_dir = download_dir.clone();
                                let target_final = dl_dir.join(&clean_name);
                                let vid_temp_name = format!("{}.video.part", clean_name);
                                let aud_temp_name = format!("{}.audio.part", clean_name);
                                let v_job_id = format!("{}-v", job_id);
                                let a_job_id = format!("{}-a", job_id);
                                let completed_name = clean_name.clone();

                                tokio::spawn(async move {
                                    // 1. Download video track
                                    let v_job_res = eng.prepare_job(&v_job_id, &url, &vid_temp_name, dl_dir.clone(), connections).await;
                                    let a_job_res = eng.prepare_job(&a_job_id, &audio_stream_url, &aud_temp_name, dl_dir.clone(), connections).await;

                                    if let (Ok(_v_job), Ok(_a_job)) = (v_job_res, a_job_res) {
                                        let (v_tx, mut v_rx) = mpsc::channel(100);
                                        let (a_tx, mut a_rx) = mpsc::channel(100);
                                        tokio::spawn(async move { while let Some(_) = v_rx.recv().await {} });
                                        tokio::spawn(async move { while let Some(_) = a_rx.recv().await {} });

                                        let v_down = eng.start_download(&v_job_id, CancellationToken::new(), v_tx);
                                        let a_down = eng.start_download(&a_job_id, CancellationToken::new(), a_tx);

                                        let (v_res, a_res) = tokio::join!(v_down, a_down);
                                        if let (Ok(v_path), Ok(a_path)) = (v_res, a_res) {
                                            eprintln!("[DownloadForge Bridge] Muxing video and audio with FFmpeg...");
                                            if let Ok(()) = mux_video_and_audio(&v_path, &a_path, &target_final) {
                                                let _ = std::fs::remove_file(v_path);
                                                let _ = std::fs::remove_file(a_path);
                                                send_desktop_notification(
                                                    "DownloadForge Complete",
                                                    &format!("Finished downloading: {}", completed_name),
                                                );
                                            }
                                        }
                                    }
                                });

                                NativeResponse::success_download(job_id, clean_name)
                            } else {
                                // Fallback: Standard single-stream download via bridge process
                                match engine
                                    .prepare_job(&job_id, &url, &clean_name, download_dir.clone(), connections)
                                    .await
                                {
                                    Ok(job) => {
                                        send_desktop_notification(
                                            "DownloadForge",
                                            &format!("Downloading: {}", job.filename),
                                        );

                                        if start_now.unwrap_or(true) {
                                            let eng = Arc::clone(&engine);
                                            let j_id = job.id.clone();
                                            let finish_name = job.filename.clone();
                                            tokio::spawn(async move {
                                                let cancel = CancellationToken::new();
                                                let (tx, mut rx) = mpsc::channel(100);
                                                tokio::spawn(async move {
                                                    while let Some(_evt) = rx.recv().await {}
                                                });
                                                if let Ok(_) = eng.start_download(&j_id, cancel, tx).await {
                                                    send_desktop_notification(
                                                        "DownloadForge Complete",
                                                        &format!("Download complete: {}", finish_name),
                                                    );
                                                }
                                            });
                                        }
                                        NativeResponse::success_download(job.id, job.filename)
                                    }
                                    Err(err) => {
                                        eprintln!("[DownloadForge Bridge] Prepare job error: {}", err);
                                        NativeResponse::error(format!("Failed to prepare job: {}", err))
                                    }
                                }
                            }
                        }
                    }
                    Ok(NativeRequest::Formats { url: _ }) => {
                        NativeResponse::success_ping()
                    }
                    Err(parse_err) => {
                        eprintln!("[DownloadForge Bridge] JSON parse error: {}", parse_err);
                        NativeResponse::error(format!("Malformed native message JSON: {}", parse_err))
                    }
                };

                let resp_bytes = serde_json::to_vec(&resp).unwrap();
                if let Err(e) = write_frame(&mut out_stream, &resp_bytes).await {
                    eprintln!("[DownloadForge Bridge] Failed to write frame to stdout: {}", e);
                    break;
                }
            }
            Ok(None) => {
                eprintln!("[DownloadForge Bridge] Browser closed stdin (EOF). Exiting cleanly.");
                break;
            }
            Err(e) => {
                eprintln!("[DownloadForge Bridge] Framing error: {}", e);
                let err_resp = NativeResponse::error(e.to_string());
                let payload = serde_json::to_vec(&err_resp).unwrap();
                let _ = write_frame(&mut out_stream, &payload).await;
                break;
            }
        }
    }
}
