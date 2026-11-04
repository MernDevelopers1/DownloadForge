mod framing;
mod protocol;

use download_files::sanitize_filename;
use download_core::DownloadEngine;
use download_storage::Storage;
use framing::{read_frame, write_frame};
use protocol::{validate_url, NativeRequest, NativeResponse};
use std::io::IsTerminal;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use tokio::io::{stdin, stdout, AsyncWriteExt};
use uuid::Uuid;

fn is_dir_writable(path: &std::path::Path) -> bool {
    if std::fs::create_dir_all(path).is_err() {
        return false;
    }
    let test_path = path.join(".df_write_test");
    if std::fs::write(&test_path, b"1").is_ok() {
        let _ = std::fs::remove_file(test_path);
        true
    } else {
        false
    }
}

fn get_default_download_dir() -> PathBuf {
    if let Ok(home) = std::env::var("HOME") {
        let home_dl = PathBuf::from(home).join("Downloads");
        if is_dir_writable(&home_dl) {
            return home_dl;
        }
    }

    let candidates = [
        PathBuf::from("/run/media/mern-developer/7027e68a-3cba-440a-959e-c945759fc2a7/Projects/IDM CLONE IN NATIVE/Downloads"),
        std::env::temp_dir().join("downloadforge").join("downloads"),
    ];

    for candidate in &candidates {
        if is_dir_writable(candidate) {
            return candidate.clone();
        }
    }

    std::env::temp_dir()
}

fn get_parts_dir() -> PathBuf {
    let tmp_parts = std::env::temp_dir().join("downloadforge").join("parts");
    if is_dir_writable(&tmp_parts) {
        return tmp_parts;
    }

    let candidates = [
        PathBuf::from("/run/media/mern-developer/7027e68a-3cba-440a-959e-c945759fc2a7/Projects/IDM CLONE IN NATIVE/Downloads/.parts"),
        std::env::temp_dir().join("downloadforge_parts"),
    ];

    for candidate in &candidates {
        if is_dir_writable(candidate) {
            return candidate.clone();
        }
    }

    std::env::temp_dir()
}

fn get_desktop_gui_path() -> Option<PathBuf> {
    if let Ok(gui_env) = std::env::var("DOWNLOADFORGE_DESKTOP") {
        let p = PathBuf::from(gui_env);
        if p.exists() {
            return Some(p);
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            let candidate = parent.join("downloadforge-desktop");
            if candidate.exists() {
                return Some(candidate);
            }
            let desktop_dir = parent.join("desktop").join("build").join("downloadforge-desktop");
            if desktop_dir.exists() {
                return Some(desktop_dir);
            }
        }
    }
    let run_script = PathBuf::from("/run/media/mern-developer/7027e68a-3cba-440a-959e-c945759fc2a7/Projects/IDM CLONE IN NATIVE/downloadforge/run-desktop.sh");
    if run_script.exists() {
        return Some(run_script);
    }
    let canonical = PathBuf::from("/run/media/mern-developer/7027e68a-3cba-440a-959e-c945759fc2a7/Projects/IDM CLONE IN NATIVE/downloadforge/desktop/build/downloadforge-desktop");
    if canonical.exists() {
        return Some(canonical);
    }
    None
}

fn ensure_gui_running() {
    let socket_path = "/tmp/downloadforge.sock";
    if !std::path::Path::new(socket_path).exists() {
        if let Some(gui) = get_desktop_gui_path() {
            eprintln!("[DownloadForge Bridge] Spawning desktop GUI because socket is not active: {:?}", gui);
            let _ = std::process::Command::new(gui).spawn();
        }
    }
}

async fn notify_gui_socket(payload: &serde_json::Value) -> bool {
    let socket_path = "/tmp/downloadforge.sock";
    let mut bytes = match serde_json::to_vec(payload) {
        Ok(b) => b,
        Err(_) => return false,
    };
    bytes.push(b'\n');

    for _ in 0..30 {
        if let Ok(mut stream) = tokio::net::UnixStream::connect(socket_path).await {
            if stream.write_all(&bytes).await.is_ok() {
                let _ = stream.shutdown().await;
                return true;
            }
        }
        tokio::time::sleep(tokio::time::Duration::from_millis(100)).await;
    }
    false
}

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
                    let _ = notify_gui_socket(&serde_json::json!({ "action": "show_window" })).await;
                }
            }
        } else {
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
    let args: Vec<String> = std::env::args().collect();
    let is_browser = args.iter().any(|a| {
        a.starts_with("chrome-extension://")
            || a.contains("@native.local")
            || a.contains("@morluto.local")
            || a.ends_with(".json")
    });

    if !is_browser && (std::io::stdin().is_terminal() || args.len() <= 1 || args.contains(&"--gui".to_string()) || args.iter().any(|a| a.starts_with("http://") || a.starts_with("https://"))) {
        if let Some(gui) = get_desktop_gui_path() {
            eprintln!("[DownloadForge Bridge] Launching desktop GUI interface: {:?}", gui);
            let mut cmd = std::process::Command::new(gui);
            cmd.args(&args[1..]);
            match cmd.spawn() {
                Ok(mut child) => {
                    let _ = child.wait();
                    return;
                }
                Err(e) => {
                    eprintln!("[DownloadForge Bridge] Failed to spawn desktop GUI: {}", e);
                }
            }
        }
    }

    eprintln!("[DownloadForge Bridge] Starting native host IPC session...");

    let parts_dir = get_parts_dir();
    let download_dir = get_default_download_dir();
    let _ = std::fs::create_dir_all(&parts_dir);
    let _ = std::fs::create_dir_all(&download_dir);

    let active_tasks = Arc::new(AtomicUsize::new(0));

    let db_dir = parts_dir.parent().unwrap_or(&parts_dir);
    let _ = std::fs::create_dir_all(db_dir);
    let db_path = db_dir.join("downloads.db");
    let _storage = Storage::open(&db_path).ok();

    let _engine = match DownloadEngine::new(&parts_dir) {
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
                        referer,
                        request_headers,
                        start_now: _,
                        output_format: _,
                        audio_url,
                        youtube_format: _,
                        sabr,
                    }) => {
                        eprintln!("[DownloadForge Bridge] Received download request for: {}", url);

                        let is_sabr = sabr.is_some() || url.contains("googlevideo.com/videoplayback");
                        let is_page_url = url.contains("youtube.com/watch") || url.contains("youtube.com/shorts");

                        if is_page_url && !is_sabr {
                            NativeResponse::error("Please wait a moment for the video stream to load, then select a format.")
                        } else if let Err(e) = validate_url(&url) {
                            NativeResponse::error(e)
                        } else {
                            let job_id = Uuid::new_v4().to_string();
                            let raw_name = match filename {
                                Some(ref name) if !name.is_empty() => sanitize_filename(name),
                                _ => {
                                    let derived = url.split('?').next().unwrap_or(&url);
                                    let candidate = derived.rsplit('/').next().unwrap_or("video.mp4");
                                    sanitize_filename(candidate)
                                }
                            };
                            let mut clean_name = if raw_name.to_lowercase().ends_with(".m3u8") {
                                let base = &raw_name[..raw_name.len() - 5];
                                format!("{}.mp4", if base.is_empty() { "video" } else { base })
                            } else {
                                raw_name
                            };
                            if !clean_name.contains('.') {
                                clean_name = format!("{}.mp4", clean_name);
                            }

                            ensure_gui_running();

                            let is_media_stream = sabr.is_some()
                                || url.contains("googlevideo.com")
                                || audio_url.is_some()
                                || url.contains(".m3u8")
                                || url.contains(".mp4")
                                || url.contains(".webm")
                                || url.contains(".m4v")
                                || url.contains(".mov")
                                || url.contains(".flv")
                                || url.contains(".ts")
                                || url.contains(".mp3")
                                || url.contains(".m4a")
                                || url.contains("/videoplayback")
                                || url.contains("/manifest")
                                || url.contains("/playlist")
                                || request_headers.is_some();

                            let mut merged_headers = request_headers.unwrap_or_default();
                            if let Some(ref ref_url) = referer {
                                if !ref_url.is_empty() {
                                    merged_headers.entry("referer".to_string()).or_insert_with(|| ref_url.clone());
                                    merged_headers.entry("Referer".to_string()).or_insert_with(|| ref_url.clone());
                                }
                            }

                            let payload = serde_json::json!({
                                "action": "download",
                                "job_id": job_id,
                                "url": url,
                                "filename": clean_name,
                                "audio_url": audio_url,
                                "sabr": sabr,
                                "headers": merged_headers,
                                "category": if is_media_stream { "Video" } else { "Other" }
                            });

                            let delivered = notify_gui_socket(&payload).await;
                            let _ = notify_gui_socket(&serde_json::json!({ "action": "show_window" })).await;

                            send_desktop_notification(
                                "DownloadForge",
                                &format!("Download added to DownloadForge:\n{}", clean_name),
                            );

                            if delivered {
                                NativeResponse::success_download(job_id, clean_name)
                            } else {
                                NativeResponse::error("Could not communicate with DownloadForge desktop application.")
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
                    while active_tasks.load(Ordering::SeqCst) > 0 {
                        tokio::time::sleep(tokio::time::Duration::from_millis(250)).await;
                    }
                    break;
                }
            }
            Ok(None) => {
                eprintln!("[DownloadForge Bridge] Browser closed stdin (EOF).");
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
