//! Native async YouTube SABR stream downloader and UMP frame dispatcher.

use crate::protos::*;
use crate::session::{NormalizedSabrSession, SessionError};
use crate::ump::{UmpPartId, UmpReader};
use download_core::engine::ProgressEvent;
use download_core::muxer::mux_video_and_audio;
use download_core::segment::Segment;
use download_core::state::DownloadStatus;
use download_files::resolve_unique_path;
use download_http::HttpClient;
use futures_util::StreamExt;
use prost::Message;
use reqwest::header::{HeaderMap, HeaderName, HeaderValue, ACCEPT, CONTENT_TYPE, USER_AGENT};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Instant;
use thiserror::Error;
use tokio::fs::File;
use tokio::io::AsyncWriteExt;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

#[derive(Error, Debug)]
pub enum SabrStreamError {
    #[error("Session error: {0}")]
    Session(#[from] SessionError),
    #[error("Network HTTP error: {0}")]
    Http(#[from] reqwest::Error),
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("SABR Protocol Error from YouTube server: type={0}, code={1}")]
    ServerSabrError(String, i32),
    #[error("YouTube server returned unexpected HTTP status: {0}")]
    HttpStatus(u16),
    #[error("Protobuf decode error: {0}")]
    Decode(#[from] prost::DecodeError),
    #[error("Media muxer error: {0}")]
    Muxer(#[from] download_core::muxer::MuxerError),
    #[error("Destination URL was blocked by public_only policy")]
    Blocked,
    #[error("Download was cancelled")]
    Cancelled,
    #[error("YouTube sent no media: {0}")]
    NoMedia(String),
}

/// Consecutive answers without media after which a SABR session is given up.
const MAX_EMPTY_RESPONSES: u32 = 3;

#[allow(dead_code)]
#[derive(Debug, Clone)]
struct ActiveTrackHeader {
    header_id: u32,
    itag: i32,
    segment_num: i32,
    is_init: bool,
    is_video: bool,
}

pub struct SabrDownloader {
    session: NormalizedSabrSession,
    dest_dir: PathBuf,
    filename: String,
    headers: HashMap<String, String>,
}

impl SabrDownloader {
    pub fn new(
        session: NormalizedSabrSession,
        dest_dir: PathBuf,
        filename: String,
        headers: HashMap<String, String>,
    ) -> Self {
        Self {
            session,
            dest_dir,
            filename,
            headers,
        }
    }

    /// The session this downloader streams (video id and the formats the user picked).
    pub fn session(&self) -> &NormalizedSabrSession {
        &self.session
    }

    pub async fn execute(
        &self,
        job_id: &str,
        parts_dir: &Path,
        cancel_token: CancellationToken,
        progress_tx: mpsc::Sender<ProgressEvent>,
    ) -> Result<PathBuf, SabrStreamError> {
        let client = HttpClient::new()
            .map_err(|e| SabrStreamError::Io(std::io::Error::other(e.to_string())))?;
        self.execute_with(&client, job_id, parts_dir, cancel_token, progress_tx)
            .await
    }

    /// Runs the SABR job through the engine's shared `HttpClient` so configured proxy applies.
    pub async fn execute_with(
        &self,
        http_client: &HttpClient,
        job_id: &str,
        parts_dir: &Path,
        cancel_token: CancellationToken,
        progress_tx: mpsc::Sender<ProgressEvent>,
    ) -> Result<PathBuf, SabrStreamError> {
        self.execute_with_policy(
            http_client,
            job_id,
            parts_dir,
            cancel_token,
            progress_tx,
            false,
        )
        .await
    }

    /// Runs the SABR job through the engine's shared `HttpClient` with optional `public_only` enforcement.
    pub async fn execute_with_policy(
        &self,
        http_client: &HttpClient,
        job_id: &str,
        parts_dir: &Path,
        cancel_token: CancellationToken,
        progress_tx: mpsc::Sender<ProgressEvent>,
        public_only: bool,
    ) -> Result<PathBuf, SabrStreamError> {
        let clean_filename = if self.filename.trim().is_empty() {
            format!("{}.mp4", self.session.video_id)
        } else {
            let mut name = self.filename.clone();
            if !name.contains('.') {
                name = format!("{}.mp4", name);
            }
            name
        };

        let final_dest_path = resolve_unique_path(&self.dest_dir, &clean_filename).await;

        // The engine's parts directory (it was /tmp: a RAM disk on many systems, and the
        // files of a deleted job were never removed).
        tokio::fs::create_dir_all(parts_dir).await?;

        let has_video = self.session.video_format.is_some();
        let video_part_path = parts_dir.join(format!("{}.video.mp4", job_id));
        let audio_part_path = parts_dir.join(format!("{}.audio.mp4", job_id));

        let mut video_file = if has_video {
            Some(File::create(&video_part_path).await?)
        } else {
            None
        };
        let mut audio_file = File::create(&audio_part_path).await?;

        let mut current_stream_url = self.session.server_abr_streaming_url.clone();
        check_stream_url(http_client, &current_stream_url, public_only).await?;
        let mut playback_cookie: Option<Vec<u8>> = None;
        let mut sabr_contexts: Vec<SabrContext> = Vec::new();
        let mut player_time_ms = 0i64;
        let start_time = Instant::now();

        let mut video_end_segment = -1i32;
        let mut audio_end_segment = -1i32;
        let mut video_last_completed_segment = -1i32;
        let mut audio_last_completed_segment = -1i32;

        let mut total_downloaded = 0u64;
        let total_expected = self.session.total_expected_bytes;

        let client = http_client.raw_client(public_only);

        let mut active_headers: HashMap<u32, ActiveTrackHeader> = HashMap::new();

        let mut request_num = 0;
        let max_requests = 5000; // safety ceiling
        let mut empty_responses = 0u32;
        let mut protection_status: Option<i32> = None;
        let mut finished = false;

        while request_num < max_requests {
            if cancel_token.is_cancelled() {
                return Err(SabrStreamError::Cancelled);
            }

            let video_done = !has_video
                || (video_end_segment > 0 && video_last_completed_segment >= video_end_segment);
            let audio_done =
                audio_end_segment > 0 && audio_last_completed_segment >= audio_end_segment;

            if video_done && audio_done {
                finished = true;
                break;
            }

            request_num += 1;
            let downloaded_before = total_downloaded;
            let elapsed_ms = start_time.elapsed().as_millis() as i64;

            // Build ClientAbrState
            let enabled_bitfield = if has_video { 3 } else { 2 };
            let video_cap = self
                .session
                .video_format
                .as_ref()
                .map(|v| VideoFormatCapability {
                    video_codec: Some(1), // H.264
                    efficient: Some(true),
                    max_height: v.height,
                    max_width: v.width,
                    max_framerate: v.fps,
                    max_bitrate_bps: v.bitrate.map(|b| b as i32),
                    is_10_bit_supported: Some(false),
                });
            let audio_cap = AudioFormatCapability {
                audio_codec: Some(1), // AAC
                num_channels: Some(2),
                max_bitrate_bps: self.session.audio_format.bitrate.map(|b| b as i32),
            };

            let media_caps = MediaCapabilities {
                video_format_capabilities: video_cap.into_iter().collect(),
                audio_format_capabilities: vec![audio_cap],
                hdr_mode_bitmask: Some(0),
            };

            let abr_state = ClientAbrState {
                time_since_last_manual_format_selection_ms: Some(0),
                last_manual_selected_resolution: self
                    .session
                    .video_format
                    .as_ref()
                    .and_then(|v| v.height),
                sticky_resolution: self.session.video_format.as_ref().and_then(|v| v.height),
                client_viewport_is_flexible: Some(false),
                bandwidth_estimate: Some(15_000_000), // 15 Mbps
                player_time_ms: Some(player_time_ms),
                time_since_last_seek: Some(elapsed_ms),
                visibility: Some(2), // fullscreen
                elapsed_wall_time_ms: Some(elapsed_ms),
                media_capabilities: Some(media_caps),
                time_since_last_action_ms: Some(elapsed_ms),
                enabled_track_types_bitfield: Some(enabled_bitfield),
                drc_enabled: Some(false),
                audio_track_id: self.session.audio_format.audio_track_id.clone(),
                enable_sabr_host_fallback: Some(true),
                enable_voice_boost: Some(false),
            };

            let selected_audio_ids = vec![FormatId {
                itag: Some(self.session.audio_format.itag),
                last_modified: self
                    .session
                    .audio_format
                    .last_modified
                    .as_ref()
                    .and_then(|s| s.parse::<u64>().ok()),
                xtags: self.session.audio_format.xtags.clone(),
            }];
            let mut selected_video_ids = Vec::new();
            if let Some(ref v) = self.session.video_format {
                selected_video_ids.push(FormatId {
                    itag: Some(v.itag),
                    last_modified: v.last_modified.as_ref().and_then(|s| s.parse::<u64>().ok()),
                    xtags: v.xtags.clone(),
                });
            }

            let client_info = ClientInfo {
                hl: self.session.client_info.hl.clone(),
                device_make: self.session.client_info.device_make.clone(),
                device_model: self.session.client_info.device_model.clone(),
                client_name: self.session.client_info.client_name.or(Some(1)),
                client_version: self
                    .session
                    .client_info
                    .client_version
                    .clone()
                    .or_else(|| Some("2.20241031.01.00".to_string())),
                os_name: self.session.client_info.os_name.clone(),
                os_version: self.session.client_info.os_version.clone(),
            };

            let streamer_context = StreamerContext {
                client_info: Some(client_info),
                po_token: self.session.po_token_bytes.clone(),
                playback_cookie: playback_cookie.clone(),
                sabr_contexts: sabr_contexts.clone(),
                unsent_sabr_contexts: Vec::new(),
            };

            let request = VideoPlaybackAbrRequest {
                client_abr_state: Some(abr_state),
                initialization_format_ids: Vec::new(),
                buffered_ranges: Vec::new(),
                video_playback_ustreamer_config: Some(self.session.ustreamer_config_bytes.clone()),
                selected_audio_format_ids: selected_audio_ids,
                selected_video_format_ids: selected_video_ids,
                streamer_context: Some(streamer_context),
            };

            let mut req_body = Vec::new();
            request.encode(&mut req_body).unwrap();

            // Prepare HTTP request
            let mut req_headers = HeaderMap::new();
            req_headers.insert(
                CONTENT_TYPE,
                HeaderValue::from_static("application/x-protobuf"),
            );
            req_headers.insert(ACCEPT, HeaderValue::from_static("application/vnd.yt-ump"));

            for (k, v) in &self.headers {
                let k_lower = k.to_lowercase();
                if k_lower == "content-type"
                    || k_lower == "accept"
                    || k_lower == "host"
                    || k_lower == "content-length"
                {
                    continue;
                }
                if let (Ok(hname), Ok(hval)) = (
                    HeaderName::from_bytes(k.as_bytes()),
                    HeaderValue::from_str(v),
                ) {
                    req_headers.insert(hname, hval);
                }
            }

            if !req_headers.contains_key("referer") && !req_headers.contains_key("Referer") {
                req_headers.insert(
                    HeaderName::from_static("referer"),
                    HeaderValue::from_static("https://www.youtube.com/"),
                );
            }
            if !req_headers.contains_key("origin") && !req_headers.contains_key("Origin") {
                req_headers.insert(
                    HeaderName::from_static("origin"),
                    HeaderValue::from_static("https://www.youtube.com"),
                );
            }
            if !req_headers.contains_key(USER_AGENT) {
                req_headers.insert(USER_AGENT, HeaderValue::from_static("Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36"));
            }

            // Every request, not only the first: a SabrRedirect part can point anywhere, and an
            // IP literal never reaches the public-only DNS filter (Phase 9 review).
            check_stream_url(http_client, &current_stream_url, public_only).await?;
            let response = client
                .post(&current_stream_url)
                .headers(req_headers)
                .body(req_body)
                .send()
                .await?;

            let status = response.status();
            if !status.is_success() {
                return Err(SabrStreamError::HttpStatus(status.as_u16()));
            }

            let mut stream = response.bytes_stream();
            let mut ump_reader = UmpReader::new();
            let mut part_ids: Vec<u32> = Vec::new();

            while let Some(chunk_res) = stream.next().await {
                if cancel_token.is_cancelled() {
                    return Err(SabrStreamError::Cancelled);
                }

                let chunk = chunk_res?;
                ump_reader.feed(&chunk);

                while let Some(part) = ump_reader.next_part() {
                    if part_ids.len() < 64 {
                        part_ids.push(part.part_type as u32);
                    }
                    match part.part_type {
                        UmpPartId::SabrError => {
                            if let Ok(err) = SabrError::decode(&part.data[..]) {
                                return Err(SabrStreamError::ServerSabrError(
                                    err.r#type.unwrap_or_default(),
                                    err.code.unwrap_or(0),
                                ));
                            }
                        }
                        UmpPartId::SabrRedirect => {
                            if let Ok(redir) = SabrRedirect::decode(&part.data[..]) {
                                if let Some(new_url) = redir.url {
                                    if !new_url.is_empty() {
                                        current_stream_url = new_url;
                                    }
                                }
                            }
                        }
                        UmpPartId::NextRequestPolicy => {
                            if let Ok(policy) = NextRequestPolicy::decode(&part.data[..]) {
                                if let Some(cookie) = policy.playback_cookie {
                                    playback_cookie = Some(cookie);
                                }
                            }
                        }
                        UmpPartId::SabrContextUpdate => {
                            if let Ok(ctx) = SabrContextUpdate::decode(&part.data[..]) {
                                if let (Some(t), Some(val)) = (ctx.r#type, ctx.value) {
                                    if let Some(pos) =
                                        sabr_contexts.iter().position(|c| c.r#type == Some(t))
                                    {
                                        sabr_contexts[pos].value = Some(val);
                                    } else {
                                        sabr_contexts.push(SabrContext {
                                            r#type: Some(t),
                                            value: Some(val),
                                        });
                                    }
                                }
                            }
                        }
                        UmpPartId::FormatInitializationMetadata => {
                            if let Ok(init_meta) =
                                FormatInitializationMetadata::decode(&part.data[..])
                            {
                                if let Some(ref fid) = init_meta.format_id {
                                    let itag = fid.itag.unwrap_or(0);
                                    if let Some(end_seg) = init_meta.end_segment_num {
                                        if Some(itag)
                                            == self.session.video_format.as_ref().map(|v| v.itag)
                                        {
                                            video_end_segment = end_seg as i32;
                                        } else if itag == self.session.audio_format.itag {
                                            audio_end_segment = end_seg as i32;
                                        }
                                    }
                                }
                            }
                        }
                        UmpPartId::MediaHeader => {
                            if let Ok(header) = MediaHeader::decode(&part.data[..]) {
                                let hid = header.header_id.unwrap_or(0);
                                let itag = header.itag.unwrap_or(0);
                                let is_video = Some(itag)
                                    == self.session.video_format.as_ref().map(|v| v.itag);
                                let is_init = header.is_initialization_segment.unwrap_or(false);
                                let seg_num = header.segment_num.unwrap_or(0);

                                if let (Some(s), Some(d)) = (header.start_ms, header.duration_ms) {
                                    player_time_ms = player_time_ms.max(s + d);
                                }

                                active_headers.insert(
                                    hid,
                                    ActiveTrackHeader {
                                        header_id: hid,
                                        itag,
                                        segment_num: seg_num,
                                        is_init,
                                        is_video,
                                    },
                                );
                            }
                        }
                        UmpPartId::Media => {
                            if !part.data.is_empty() {
                                let hid = part.data[0] as u32;
                                let payload = &part.data[1..];
                                total_downloaded += payload.len() as u64;

                                if let Some(info) = active_headers.get(&hid) {
                                    if info.is_video {
                                        if let Some(ref mut vf) = video_file {
                                            vf.write_all(payload).await?;
                                        }
                                    } else {
                                        audio_file.write_all(payload).await?;
                                    }
                                }

                                // Emit progress update
                                let elapsed_sec = start_time.elapsed().as_secs_f64().max(0.001);
                                let speed = (total_downloaded as f64 / elapsed_sec) as u64;
                                let percent = match total_expected {
                                    Some(tot) if tot > 0 => {
                                        ((total_downloaded as f64 / tot as f64) * 100.0).min(99.0)
                                    }
                                    _ => 0.0,
                                };

                                let evt = ProgressEvent {
                                    job_id: job_id.to_string(),
                                    total_bytes: total_expected,
                                    downloaded_bytes: total_downloaded,
                                    speed_bytes_per_sec: speed,
                                    percent,
                                    status: DownloadStatus::Downloading,
                                    active_connections: 1,
                                    segments: vec![Segment {
                                        index: 0,
                                        start: 0,
                                        end: total_expected.unwrap_or(u64::MAX),
                                        downloaded: total_downloaded,
                                        done: false,
                                    }],
                                    error_code: None,
                                    error_message: None,
                                    filename: None,
                                    final_path: None,
                                };
                                let _ = progress_tx.try_send(evt);
                            }
                        }
                        UmpPartId::MediaEnd => {
                            if !part.data.is_empty() {
                                let hid = part.data[0] as u32;
                                if let Some(info) = active_headers.remove(&hid) {
                                    if info.is_video {
                                        if !info.is_init {
                                            video_last_completed_segment =
                                                video_last_completed_segment.max(info.segment_num);
                                        }
                                    } else if !info.is_init {
                                        audio_last_completed_segment =
                                            audio_last_completed_segment.max(info.segment_num);
                                    }
                                }
                            }
                        }
                        UmpPartId::EndOfTrack => {
                            // Track finished
                        }
                        UmpPartId::StreamProtectionStatus => {
                            if let Ok(p) = StreamProtectionStatus::decode(&part.data[..]) {
                                protection_status = p.status;
                            }
                        }
                        _ => {}
                    }
                }
            }

            // A server that keeps answering without media (no PO token, expired session) used
            // to be asked 5000 times, after which two empty files were muxed.
            if total_downloaded == downloaded_before {
                tracing::info!(
                    "[download-sabr] request {request_num} for job {job_id}: no media; parts {:?}; po_token {}; client {:?} {:?}",
                    part_ids,
                    self.session.po_token_bytes.as_ref().map_or(0, |t| t.len()),
                    self.session.client_info.client_name,
                    self.session.client_info.client_version
                );
                empty_responses += 1;
                if empty_responses >= MAX_EMPTY_RESPONSES {
                    break;
                }
            } else {
                empty_responses = 0;
            }
        }

        if !finished {
            drop(video_file);
            drop(audio_file);
            let _ = tokio::fs::remove_file(&video_part_path).await;
            let _ = tokio::fs::remove_file(&audio_part_path).await;
            let reason = match protection_status {
                Some(2) | Some(3) => "YouTube requires a PO token (attestation) for this video. Play it in the browser for a few seconds, then download again from the DownloadForge menu".to_string(),
                _ if total_downloaded == 0 => format!(
                    "{empty_responses} answers in a row without media. Reopen the video in the browser and download again (the PO token or session may have expired)"
                ),
                _ => format!("the stream stopped after {total_downloaded} bytes before both tracks ended; reopen the video and download again"),
            };
            tracing::warn!("[download-sabr] {} for job {job_id}", reason);
            return Err(SabrStreamError::NoMedia(reason));
        }

        // Flush and close temp files
        if let Some(ref mut vf) = video_file {
            vf.flush().await?;
        }
        audio_file.flush().await?;
        drop(video_file);
        drop(audio_file);

        if cancel_token.is_cancelled() {
            let _ = tokio::fs::remove_file(&video_part_path).await;
            let _ = tokio::fs::remove_file(&audio_part_path).await;
            return Err(SabrStreamError::Cancelled);
        }

        // Emit assembling status
        let assembling_evt = ProgressEvent {
            job_id: job_id.to_string(),
            total_bytes: total_expected,
            downloaded_bytes: total_downloaded,
            speed_bytes_per_sec: 0,
            percent: 99.0,
            status: DownloadStatus::Assembling,
            active_connections: 0,
            segments: Vec::new(),
            error_code: None,
            error_message: None,
            filename: None,
            final_path: None,
        };
        let _ = progress_tx.send(assembling_evt).await;

        // Ensure destination parent directory exists
        if let Some(parent) = final_dest_path.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }

        if has_video {
            mux_video_and_audio(&video_part_path, &audio_part_path, &final_dest_path)?;
            let _ = tokio::fs::remove_file(&video_part_path).await;
            let _ = tokio::fs::remove_file(&audio_part_path).await;
        } else {
            // Audio only
            tokio::fs::rename(&audio_part_path, &final_dest_path).await?;
        }

        let final_size = tokio::fs::metadata(&final_dest_path)
            .await
            .map(|m| m.len())
            .unwrap_or(total_downloaded);

        // Final complete event
        let complete_evt = ProgressEvent {
            job_id: job_id.to_string(),
            total_bytes: Some(final_size),
            downloaded_bytes: final_size,
            speed_bytes_per_sec: 0,
            percent: 100.0,
            status: DownloadStatus::Complete,
            active_connections: 0,
            segments: Vec::new(),
            error_code: None,
            error_message: None,
            filename: None,
            final_path: None,
        };
        let _ = progress_tx.send(complete_evt).await;

        Ok(final_dest_path)
    }
}

/// The public-only check for each SABR request URL: the page's `serverAbrStreamingUrl` and
/// every `SabrRedirect` the server sends later.
async fn check_stream_url(
    http_client: &HttpClient,
    url: &str,
    public_only: bool,
) -> Result<(), SabrStreamError> {
    if !public_only {
        return Ok(());
    }
    let parsed = reqwest::Url::parse(url).map_err(|_| SabrStreamError::Blocked)?;
    http_client
        .check_public(&parsed)
        .await
        .map_err(|_| SabrStreamError::Blocked)
}

#[cfg(test)]
mod policy_tests {
    use super::*;
    use download_http::ProxyConfig;

    /// Phase 9 review: a redirect target is checked like the first URL (an IP literal never
    /// reaches the public-only DNS filter).
    #[tokio::test]
    async fn public_only_refuses_private_redirect_targets() {
        let http_client = HttpClient::new().unwrap();
        for url in [
            "http://10.0.0.1/videoplayback",
            "http://127.0.0.1:9/videoplayback",
            "http://[::1]/videoplayback",
            "not a url",
        ] {
            assert!(
                matches!(
                    check_stream_url(&http_client, url, true).await,
                    Err(SabrStreamError::Blocked)
                ),
                "{url} must be blocked"
            );
            assert!(check_stream_url(&http_client, url, false).await.is_ok());
        }
        assert!(check_stream_url(
            &http_client,
            "https://rr1---sn.googlevideo.com/videoplayback",
            true
        )
        .await
        .is_ok());
    }

    /// P10-0: A manual proxy that forwards host names must not allow a SABR job to reach a
    /// private or loopback destination when public_only is enforced.
    #[tokio::test]
    async fn public_only_refuses_private_hostnames_through_manual_proxy() {
        let proxy = ProxyConfig::from_settings("manual", "http", "127.0.0.1", 8080, "", None, "");
        let http_client = HttpClient::with_proxy(proxy).unwrap();

        // A hostname that is NOT literally "localhost" (so check_url passes it), but resolves
        // locally to loopback (127.0.1.1 or ::1).
        let host = std::fs::read_to_string("/etc/hostname")
            .unwrap_or_default()
            .trim()
            .to_string();
        let mut name = None;
        for cand in [host.as_str(), "ip6-localhost", "localhost.localdomain"] {
            if cand.is_empty() {
                continue;
            }
            if let Ok(mut addrs) = tokio::net::lookup_host((cand, 80)).await {
                if addrs.any(|a| !download_http::policy::is_public_ip(a.ip())) {
                    name = Some(cand.to_string());
                    break;
                }
            }
        }
        let Some(name) = name else {
            return;
        };

        let target_url = format!("http://{name}/videoplayback");
        let res = check_stream_url(&http_client, &target_url, true).await;
        assert!(
            matches!(res, Err(SabrStreamError::Blocked)),
            "expected Blocked, got {res:?}"
        );

        // When public_only is false, it should be allowed
        let res_no_pub = check_stream_url(&http_client, &target_url, false).await;
        assert!(res_no_pub.is_ok());
    }
}
