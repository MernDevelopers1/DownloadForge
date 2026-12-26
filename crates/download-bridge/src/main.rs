//! downloadforge-bridge: browser native-messaging host.
//!
//! Reads length-prefixed JSON from the browser on stdin, validates it, and forwards accepted
//! downloads to the running desktop app over authenticated local IPC (see `ipc.rs`). The bridge
//! never downloads anything itself and never accepts filesystem paths from the browser.

mod framing;
mod ipc;
mod protocol;

use download_files::sanitize_filename;
use framing::{read_frame, write_frame};
use ipc::launch_desktop;
use protocol::{validate_url, NativeRequest, NativeResponse, RulesPayload};
use std::io::IsTerminal;
use tokio::io::{stdin, stdout};
use uuid::Uuid;

#[cfg(target_os = "linux")]
fn send_desktop_notification(title: &str, message: &str) {
    let (title, message) = (title.to_string(), message.to_string());
    tokio::spawn(async move {
        let child = tokio::process::Command::new("notify-send")
            .args([
                "-a",
                "DownloadForge",
                "-i",
                "downloadforge",
                "-A",
                "open=Open DownloadForge",
            ])
            .arg(&title)
            .arg(&message)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .spawn();
        if let Ok(child) = child {
            if let Ok(output) = child.wait_with_output().await {
                if !String::from_utf8_lossy(&output.stdout).trim().is_empty() {
                    let _ = ipc::deliver(&serde_json::json!({ "action": "show_window" })).await;
                }
            }
        }
    });
}

#[cfg(not(target_os = "linux"))]
fn send_desktop_notification(_title: &str, _message: &str) {}

fn handoff_filename(filename: Option<&str>, url: &str, is_media: bool) -> String {
    if !is_media {
        // Empty lets the engine read the attachment name after redirects.
        return filename
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(sanitize_filename)
            .unwrap_or_default();
    }
    let raw = match filename {
        Some(name) if !name.is_empty() => sanitize_filename(name),
        _ => {
            let derived = url.split(['?', '#']).next().unwrap_or(url);
            sanitize_filename(derived.rsplit('/').next().unwrap_or("download"))
        }
    };
    let mut clean = if raw.to_lowercase().ends_with(".m3u8") {
        let base = &raw[..raw.len() - 5];
        format!("{}.mp4", if base.is_empty() { "video" } else { base })
    } else {
        raw
    };
    if !clean.contains('.') {
        clean.push_str(".mp4");
    }
    clean
}

fn load_interception_rules() -> RulesPayload {
    let defaults = download_storage::TypedSettings::default();
    let db_path = ipc::data_dir().map(|d| d.join("parts").join("downloads.db"));
    if let Some(path) = db_path {
        if path.exists() {
            if let Ok(storage) = download_storage::Storage::open(&path) {
                let bi = storage
                    .get_setting_or_default("general.browser_integration")
                    .map(|v| v == "true" || v == "1")
                    .unwrap_or(defaults.browser_integration);
                let ext = storage
                    .get_setting_or_default("file_types.monitored_extensions")
                    .unwrap_or(defaults.monitored_extensions);
                let min_s = storage
                    .get_setting_or_default("file_types.min_size_bytes")
                    .ok()
                    .and_then(|v| v.parse::<u64>().ok())
                    .unwrap_or(defaults.min_file_size_bytes);
                let excl = storage
                    .get_setting_or_default("file_types.excluded_sites")
                    .unwrap_or(defaults.excluded_sites);
                return RulesPayload {
                    browser_integration: bi,
                    monitored_extensions: ext,
                    min_size_bytes: min_s,
                    excluded_sites: excl,
                };
            }
        }
    }
    RulesPayload {
        browser_integration: defaults.browser_integration,
        monitored_extensions: defaults.monitored_extensions,
        min_size_bytes: defaults.min_file_size_bytes,
        excluded_sites: defaults.excluded_sites,
    }
}

async fn handle(request: NativeRequest) -> NativeResponse {
    if let Some(v) = request.protocol_version() {
        if v != protocol::BRIDGE_PROTOCOL_VERSION {
            return NativeResponse::error(format!(
                "Bridge protocol version mismatch: extension sent {}, native host expects {}",
                v,
                protocol::BRIDGE_PROTOCOL_VERSION
            ));
        }
    }
    match request {
        NativeRequest::Ping { .. } => NativeResponse::success_ping(),
        NativeRequest::Rules { .. } => NativeResponse::success_rules(load_interception_rules()),
        NativeRequest::Formats { .. } => NativeResponse::success_ping(),
        NativeRequest::Download {
            url,
            filename,
            referer,
            request_headers,
            audio_url,
            sabr,
            dash_manifest,
            dash_height,
            base_url,
            output_format,
            ..
        } => {
            let dash_height = dash_height
                .filter(|h| (144..=4320).contains(h))
                .filter(|_| dash_manifest.is_some());
            // P7-7: the chosen output (MP3/M4A conversion, remux, SRT subtitles); anything else
            // is dropped rather than passed to the desktop.
            let output_format = output_format
                .map(|f| f.trim().to_ascii_lowercase())
                .filter(|f| ["mp3", "m4a", "mkv", "mp4", "srt"].contains(&f.as_str()));
            let is_sabr = sabr.is_some() || url.contains("googlevideo.com/videoplayback");
            let is_dash_manifest = dash_manifest.is_some();
            let is_page_url =
                url.contains("youtube.com/watch") || url.contains("youtube.com/shorts");
            if is_page_url && !is_sabr {
                return NativeResponse::error(
                    "Please wait a moment for the video stream to load, then select a format.",
                );
            }
            if !is_dash_manifest || !url.is_empty() {
                if let Err(e) = validate_url(&url) {
                    return NativeResponse::error(e);
                }
            }
            if let Some(b) = &base_url {
                if let Err(e) = validate_url(b) {
                    return NativeResponse::error(e);
                }
            }
            if let Some(a) = &audio_url {
                if let Err(e) = validate_url(a) {
                    return NativeResponse::error(e);
                }
            }

            let job_id = Uuid::new_v4().to_string();
            let is_media = is_sabr
                || is_dash_manifest
                || audio_url.is_some()
                || url
                    .split(['?', '#'])
                    .next()
                    .unwrap_or("")
                    .to_ascii_lowercase()
                    .ends_with(".m3u8");
            let clean_name = handoff_filename(
                filename.as_deref(),
                if url.is_empty() {
                    base_url.as_deref().unwrap_or("video.mp4")
                } else {
                    &url
                },
                is_media,
            );
            let mut headers = request_headers.unwrap_or_default();
            if let Some(r) = referer.filter(|r| !r.is_empty()) {
                if !headers.keys().any(|k| k.eq_ignore_ascii_case("referer")) {
                    headers.insert("Referer".to_string(), r);
                }
            }
            // Only a filename is forwarded; the desktop app alone decides where files are saved.
            let payload = serde_json::json!({
                "action": "download",
                "job_id": job_id,
                "url": url,
                "filename": clean_name,
                "audio_url": audio_url,
                "sabr": sabr,
                "dash_manifest": dash_manifest,
                "dash_height": dash_height,
                "base_url": base_url,
                "headers": headers,
                "category": if is_media { "Video" } else { "" },
                "output_format": output_format,
            });
            if !ipc::deliver(&payload).await {
                return NativeResponse::error(
                    "Could not reach the DownloadForge desktop application.",
                );
            }
            let notice = if clean_name.is_empty() {
                "Download added to DownloadForge".to_owned()
            } else {
                format!("Download added to DownloadForge:\n{clean_name}")
            };
            send_desktop_notification("DownloadForge", &notice);
            NativeResponse::success_download(job_id, clean_name)
        }
        NativeRequest::BatchLinks { links, .. } => {
            let valid_links: Vec<protocol::BatchLinkItem> = links
                .into_iter()
                .filter(|l| validate_url(&l.url).is_ok())
                .collect();
            if valid_links.is_empty() {
                return NativeResponse::error("No valid HTTP/HTTPS links provided.");
            }
            let payload = serde_json::json!({
                "action": "batch_links",
                "links": valid_links,
            });
            if !ipc::deliver(&payload).await {
                return NativeResponse::error(
                    "Could not reach the DownloadForge desktop application.",
                );
            }
            NativeResponse::success_ping()
        }
        NativeRequest::Playlist { url, headers, .. } => {
            if let Err(e) = validate_url(&url) {
                return NativeResponse::error(e);
            }
            // The page's headers go along so the desktop keeps public_only (A5.15).
            let payload = serde_json::json!({
                "action": "playlist",
                "url": url,
                "headers": headers.unwrap_or_default(),
            });
            if !ipc::deliver(&payload).await {
                return NativeResponse::error(
                    "Could not reach the DownloadForge desktop application.",
                );
            }
            NativeResponse::success_ping()
        }
    }
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().collect();
    let is_browser = args.iter().any(|a| {
        a.starts_with("chrome-extension://") || a.contains("@native.local") || a.ends_with(".json")
    });

    // Run by hand (terminal / desktop menu): open the desktop app instead of speaking stdio.
    if !is_browser
        && (std::io::stdin().is_terminal() || args.len() <= 1 || args.iter().any(|a| a == "--gui"))
    {
        launch_desktop();
        return;
    }

    eprintln!("[DownloadForge Bridge] native messaging session started");
    let mut in_stream = stdin();
    let mut out_stream = stdout();
    loop {
        let resp = match read_frame(&mut in_stream).await {
            Ok(Some(raw)) => match serde_json::from_slice::<NativeRequest>(&raw) {
                Ok(req) => handle(req).await,
                Err(e) => NativeResponse::error(format!("Malformed native message JSON: {}", e)),
            },
            Ok(None) => break, // browser closed stdin
            Err(e) => {
                let payload =
                    serde_json::to_vec(&NativeResponse::error(e.to_string())).unwrap_or_default();
                let _ = write_frame(&mut out_stream, &payload).await;
                break;
            }
        };
        let bytes = serde_json::to_vec(&resp).unwrap_or_default();
        if let Err(e) = write_frame(&mut out_stream, &bytes).await {
            eprintln!(
                "[DownloadForge Bridge] failed to write to the browser: {}",
                e
            );
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unnamed_file_defers_to_the_server_instead_of_forcing_a_video_name() {
        assert_eq!(
            handoff_filename(None, "https://cdn.example.com/opaque-id", false),
            ""
        );
        assert_eq!(
            handoff_filename(Some(""), "https://cdn.example.com/download", false),
            ""
        );
        assert_eq!(
            handoff_filename(Some("Setup.exe"), "https://x/y", false),
            "Setup.exe"
        );
        assert_eq!(
            handoff_filename(Some("clip"), "https://x/y", true),
            "clip.mp4"
        );
    }

    #[test]
    fn filenames_are_sanitized_and_never_paths() {
        assert_eq!(
            handoff_filename(Some("../../etc/passwd"), "https://x/y", false),
            "passwd"
        );
        assert_eq!(
            handoff_filename(None, "https://cdn.example.com/a/clip.m3u8?token=1", true),
            "clip.mp4"
        );
        assert_eq!(
            handoff_filename(Some("report.pdf"), "https://x/y", false),
            "report.pdf"
        );
    }

    #[tokio::test]
    async fn local_network_urls_are_rejected_before_forwarding() {
        let req: NativeRequest = serde_json::from_value(serde_json::json!({
            "action": "download", "url": "http://127.0.0.1:8080/admin", "directory": "/etc"
        }))
        .unwrap();
        let resp = handle(req).await;
        assert!(!resp.ok);
        assert!(resp.error.unwrap().contains("local or private"));
    }
}
