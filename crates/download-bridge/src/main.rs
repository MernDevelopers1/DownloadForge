//! DownloadForge Native Messaging Bridge Host
//! Secure, high-speed stdio bridge connecting Chrome/Firefox extensions to the native download engine.

pub mod framing;
pub mod protocol;

use download_core::DownloadEngine;
use download_files::sanitize_filename;
use framing::{read_frame, write_frame};
use protocol::{validate_url, NativeRequest, NativeResponse};
use std::path::PathBuf;
use std::sync::Arc;
use tokio::io::{stdin, stdout};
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

#[tokio::main]
async fn main() {
    // Crucial rule: All diagnostic logging MUST go to stderr to protect stdout framing
    eprintln!("[DownloadForge Bridge] Starting native host IPC session...");

    let parts_dir = get_parts_dir();
    let download_dir = get_default_download_dir();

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
                    }) => {
                        eprintln!("[DownloadForge Bridge] Received download request for: {}", url);
                        if let Err(e) = validate_url(&url) {
                            NativeResponse::error(e)
                        } else {
                            let job_id = Uuid::new_v4().to_string();
                            let clean_name = match filename {
                                Some(name) if !name.is_empty() => sanitize_filename(&name),
                                _ => {
                                    // Extract from URL path
                                    let derived = url.split('?').next().unwrap_or(&url);
                                    let candidate = derived.rsplit('/').next().unwrap_or("download");
                                    sanitize_filename(candidate)
                                }
                            };

                            let connections = 8; // Default 8 high-performance connections
                            match engine
                                .prepare_job(&job_id, &url, &clean_name, download_dir.clone(), connections)
                                .await
                            {
                                Ok(job) => {
                                    if start_now.unwrap_or(true) {
                                        let eng = Arc::clone(&engine);
                                        let j_id = job.id.clone();
                                        tokio::spawn(async move {
                                            let cancel = CancellationToken::new();
                                            let (tx, mut rx) = mpsc::channel(100);
                                            tokio::spawn(async move {
                                                while let Some(_evt) = rx.recv().await {}
                                            });
                                            let _ = eng.start_download(&j_id, cancel, tx).await;
                                        });
                                    }
                                    NativeResponse::success_download(job.id, job.filename)
                                }
                                Err(err) => NativeResponse::error(format!("Failed to prepare job: {}", err)),
                            }
                        }
                    }
                    Ok(NativeRequest::Formats { url: _ }) => {
                        // Formats placeholder: handled by SABR / HLS parser in later phase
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
