use crate::parser::{self, DashManifest, Representation};
use download_core::muxer;
use download_http::HttpClient;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use thiserror::Error;
use tokio::fs::OpenOptions;
use tokio::io::AsyncWriteExt;
use tokio::sync::{mpsc, Semaphore};
use tokio_util::sync::CancellationToken;
use url::Url;

#[derive(Debug, Error)]
pub enum DashError {
    #[error("Manifest parse error: {0}")]
    Parse(String),
    #[error("HTTP error: {0}")]
    Http(#[from] reqwest::Error),
    #[error("Download HTTP error: {0}")]
    DownloadHttp(#[from] download_http::HttpError),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("URL error: {0}")]
    Url(#[from] url::ParseError),
    #[error("SSRF policy blocked: {0}")]
    PolicyBlocked(String),
    #[error("Remux error: {0}")]
    Remux(String),
    #[error("Cancelled")]
    Cancelled,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DashProgress {
    pub job_id: String,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
}

pub struct DashDownloader {
    pub manifest_url: String,
    pub manifest_content: Option<String>,
    pub output_dir: PathBuf,
    pub filename: String,
    pub headers: HashMap<String, String>,
    pub max_connections: usize,
    pub public_only: bool,
}

impl DashDownloader {
    pub fn new(
        manifest_url: String,
        output_dir: PathBuf,
        filename: String,
        headers: HashMap<String, String>,
        max_connections: usize,
        public_only: bool,
    ) -> Self {
        Self {
            manifest_url,
            manifest_content: None,
            output_dir,
            filename,
            headers,
            max_connections: max_connections.clamp(1, 16),
            public_only,
        }
    }

    pub fn with_manifest_content(
        manifest_content: String,
        base_url: String,
        output_dir: PathBuf,
        filename: String,
        headers: HashMap<String, String>,
        max_connections: usize,
        public_only: bool,
    ) -> Self {
        Self {
            manifest_url: base_url,
            manifest_content: Some(manifest_content),
            output_dir,
            filename,
            headers,
            max_connections: max_connections.clamp(1, 16),
            public_only,
        }
    }

    pub async fn parse_manifest(
        http_client: &HttpClient,
        url_str: &str,
        headers: &HashMap<String, String>,
        public_only: bool,
    ) -> Result<DashManifest, DashError> {
        let parsed_url = Url::parse(url_str)?;
        if public_only {
            http_client
                .check_public(&parsed_url)
                .await
                .map_err(|e| DashError::PolicyBlocked(e.to_string()))?;
        }

        let raw_client = http_client.raw_client(public_only);
        let mut req = raw_client.get(parsed_url.clone());
        for (k, v) in headers {
            req = req.header(k, v);
        }
        let resp = req.send().await?;
        if !resp.status().is_success() {
            return Err(DashError::Parse(format!("Manifest HTTP {}", resp.status())));
        }
        // Relative URLs resolve against where the MPD finally came from (redirects).
        let final_url = resp.url().to_string();
        let text = resp.text().await?;
        parser::parse_mpd(&text, &final_url).map_err(DashError::Parse)
    }

    /// Runs the job with a fresh client (no proxy settings; tests).
    pub async fn execute(
        &self,
        job_id: &str,
        parts_dir: &Path,
        cancel_token: CancellationToken,
        progress_tx: mpsc::Sender<DashProgress>,
    ) -> Result<PathBuf, DashError> {
        let client = HttpClient::new()?;
        self.execute_with(&client, job_id, parts_dir, cancel_token, progress_tx)
            .await
    }

    /// Runs the job through `http_client`: the engine passes its shared client, so the
    /// configured proxy applies to DASH too (P7-4).
    pub async fn execute_with(
        &self,
        http_client: &HttpClient,
        job_id: &str,
        parts_dir: &Path,
        cancel_token: CancellationToken,
        progress_tx: mpsc::Sender<DashProgress>,
    ) -> Result<PathBuf, DashError> {
        let manifest = if let Some(content) = &self.manifest_content {
            parse_inline(content, &self.manifest_url)?
        } else {
            Self::parse_manifest(
                http_client,
                &self.manifest_url,
                &self.headers,
                self.public_only,
            )
            .await?
        };

        let best_video = manifest
            .video_representations
            .iter()
            .max_by_key(|r| r.bandwidth);
        let best_audio = manifest
            .audio_representations
            .iter()
            .max_by_key(|r| r.bandwidth);

        if best_video.is_none() && best_audio.is_none() {
            return Err(DashError::Parse(
                "No playable video or audio representations found in MPD".to_string(),
            ));
        }

        let clean_name = if self.filename.trim().is_empty() {
            "download.mp4".to_string()
        } else {
            self.filename.clone()
        };

        let video_dest = parts_dir.join(format!("{}.video.mp4", job_id));
        let audio_dest = parts_dir.join(format!("{}.audio.mp4", job_id));

        let total_downloaded = Arc::new(AtomicU64::new(0));

        // 1. Download video track if present
        if let Some(video_rep) = best_video {
            self.download_representation(
                job_id,
                parts_dir,
                "video",
                video_rep,
                &video_dest,
                http_client,
                total_downloaded.clone(),
                cancel_token.clone(),
                progress_tx.clone(),
            )
            .await?;
        }

        // 2. Download audio track if present
        if let Some(audio_rep) = best_audio {
            self.download_representation(
                job_id,
                parts_dir,
                "audio",
                audio_rep,
                &audio_dest,
                http_client,
                total_downloaded.clone(),
                cancel_token.clone(),
                progress_tx.clone(),
            )
            .await?;
        }

        if cancel_token.is_cancelled() {
            return Err(DashError::Cancelled);
        }

        // The final name is chosen only now, so an existing file is never overwritten.
        tokio::fs::create_dir_all(&self.output_dir).await?;
        let final_dest = download_files::resolve_unique_path(&self.output_dir, &clean_name).await;
        // Remux or move
        if best_video.is_some() && best_audio.is_some() {
            muxer::mux_video_and_audio(&video_dest, &audio_dest, &final_dest)
                .map_err(|e| DashError::Remux(e.to_string()))?;
            let _ = tokio::fs::remove_file(&video_dest).await;
            let _ = tokio::fs::remove_file(&audio_dest).await;
        } else if best_video.is_some() {
            move_file(&video_dest, &final_dest).await?;
        } else if best_audio.is_some() {
            move_file(&audio_dest, &final_dest).await?;
        }

        Ok(final_dest)
    }

    #[allow(clippy::too_many_arguments)]
    async fn download_representation(
        &self,
        job_id: &str,
        parts_dir: &Path,
        track_tag: &str,
        rep: &Representation,
        dest_path: &Path,
        http_client: &HttpClient,
        total_downloaded: Arc<AtomicU64>,
        cancel_token: CancellationToken,
        progress_tx: mpsc::Sender<DashProgress>,
    ) -> Result<(), DashError> {
        let raw_client = http_client.raw_client(self.public_only);
        let progress_state_path =
            parts_dir.join(format!("{}.{}.dash_state.json", job_id, track_tag));

        let mut completed_segments: HashSet<usize> = HashSet::new();
        if progress_state_path.exists() {
            if let Ok(content) = tokio::fs::read_to_string(&progress_state_path).await {
                if let Ok(set) = serde_json::from_str::<HashSet<usize>>(&content) {
                    completed_segments = set;
                }
            }
        }

        if rep.segments.is_empty() {
            return Err(DashError::Parse(format!(
                "the {track_tag} track lists no media segments"
            )));
        }

        // 1. Init segment (kept in memory; the track file is rebuilt from scratch at the end)
        let mut init_data = Vec::new();
        if let Some(ref init_ref) = rep.init_segment {
            let init_url = Url::parse(&init_ref.url)?;
            if self.public_only {
                http_client
                    .check_public(&init_url)
                    .await
                    .map_err(|e| DashError::PolicyBlocked(e.to_string()))?;
            }

            {
                let mut req = raw_client.get(init_url);
                for (k, v) in &self.headers {
                    req = req.header(k, v);
                }
                if let (Some(s), Some(e)) = (init_ref.range_start, init_ref.range_end) {
                    req = req.header("Range", format!("bytes={}-{}", s, e));
                }
                let resp = req.send().await?;
                check_status(&resp, init_ref.range_start.is_some(), "init segment")?;
                init_data = resp.bytes().await?.to_vec();
                total_downloaded.fetch_add(init_data.len() as u64, Ordering::Relaxed);
            }
        }

        let total_segments = rep.segments.len();
        let semaphore = Arc::new(Semaphore::new(self.max_connections.clamp(1, 8)));
        let completed_count = Arc::new(tokio::sync::Mutex::new(completed_segments));

        let mut tasks = Vec::new();

        for (idx, seg) in rep.segments.iter().enumerate() {
            // Segment files appear only complete (`.part` + rename): trust them after a quit.
            let seg_file = parts_dir.join(format!("{}.{}.seg_{}.tmp", job_id, track_tag, idx));
            let is_done = {
                let mut guard = completed_count.lock().await;
                // A segment is done only if its file is there (the state alone is no proof).
                if seg_file.exists() {
                    guard.insert(idx);
                    if let Ok(m) = std::fs::metadata(&seg_file) {
                        total_downloaded.fetch_add(m.len(), Ordering::Relaxed);
                    }
                } else {
                    guard.remove(&idx);
                }
                guard.contains(&idx)
            };
            if is_done {
                continue;
            }

            let sem = Arc::clone(&semaphore);
            let cancel = cancel_token.clone();
            let http = raw_client.clone();
            let checker = http_client.clone();
            let seg_clone = seg.clone();
            let seg_headers = self.headers.clone();
            let parts_dir_buf = parts_dir.to_path_buf();
            let job_id_str = job_id.to_string();
            let track_str = track_tag.to_string();
            let pub_only = self.public_only;
            let seg_bytes_counter = total_downloaded.clone();

            let handle = tokio::spawn(async move {
                let _permit = sem.acquire().await.map_err(|_| DashError::Cancelled)?;
                if cancel.is_cancelled() {
                    return Err(DashError::Cancelled);
                }

                let parsed = Url::parse(&seg_clone.url)?;
                if pub_only {
                    checker
                        .check_public(&parsed)
                        .await
                        .map_err(|e| DashError::PolicyBlocked(e.to_string()))?;
                }
                let mut attempts = 0;
                let bytes = loop {
                    attempts += 1;
                    if cancel.is_cancelled() {
                        return Err(DashError::Cancelled);
                    }
                    let mut req = http.get(parsed.clone());
                    for (k, v) in &seg_headers {
                        req = req.header(k, v);
                    }
                    if let (Some(s), Some(e)) = (seg_clone.range_start, seg_clone.range_end) {
                        req = req.header("Range", format!("bytes={}-{}", s, e));
                    }

                    // The request and the body race the cancel token too, not only the sleeps.
                    let sent = tokio::select! {
                        _ = cancel.cancelled() => return Err(DashError::Cancelled),
                        r = req.send() => r,
                    };
                    match sent {
                        Ok(resp) => {
                            if !resp.status().is_success() {
                                let status = resp.status();
                                if attempts <= 3
                                    && (status.is_server_error()
                                        || status == reqwest::StatusCode::TOO_MANY_REQUESTS)
                                {
                                    let retry_after = download_http::retry_after_of(resp.headers());
                                    let policy = download_core::retry::RetryPolicy::default();
                                    // None: the server asks for a longer wait than the
                                    // policy allows; fail like the engine does (Phase 9 review).
                                    if let Some(delay) = policy.delay(attempts, retry_after) {
                                        tokio::select! {
                                            _ = cancel.cancelled() => return Err(DashError::Cancelled),
                                            _ = tokio::time::sleep(delay) => continue,
                                        }
                                    }
                                }
                                check_status(&resp, seg_clone.range_start.is_some(), "segment")?;
                            }
                            check_status(&resp, seg_clone.range_start.is_some(), "segment")?;
                            let body = tokio::select! {
                                _ = cancel.cancelled() => return Err(DashError::Cancelled),
                                b = resp.bytes() => b,
                            };
                            match body {
                                Ok(b) => break b.to_vec(),
                                Err(e) => {
                                    if attempts <= 3 {
                                        let policy = download_core::retry::RetryPolicy::default();
                                        let delay = policy
                                            .delay(attempts, None)
                                            .unwrap_or(std::time::Duration::from_millis(250));
                                        tokio::select! {
                                            _ = cancel.cancelled() => return Err(DashError::Cancelled),
                                            _ = tokio::time::sleep(delay) => continue,
                                        }
                                    }
                                    return Err(DashError::Http(e));
                                }
                            }
                        }
                        Err(e) => {
                            if attempts <= 3 {
                                let policy = download_core::retry::RetryPolicy::default();
                                let delay = policy
                                    .delay(attempts, None)
                                    .unwrap_or(std::time::Duration::from_millis(250));
                                tokio::select! {
                                    _ = cancel.cancelled() => return Err(DashError::Cancelled),
                                    _ = tokio::time::sleep(delay) => continue,
                                }
                            }
                            return Err(DashError::Http(e));
                        }
                    }
                };

                let seg_path =
                    parts_dir_buf.join(format!("{}.{}.seg_{}.tmp", job_id_str, track_str, idx));
                let partial = seg_path.with_extension("tmp.part");
                tokio::fs::write(&partial, &bytes).await?;
                tokio::fs::rename(&partial, &seg_path).await?;
                // Progress counts bytes as segments arrive (it stayed at 0 until stitching).
                seg_bytes_counter.fetch_add(bytes.len() as u64, Ordering::Relaxed);

                Ok::<usize, DashError>(idx)
            });

            tasks.push(handle);
        }

        for task in tasks {
            if cancel_token.is_cancelled() {
                return Err(DashError::Cancelled);
            }
            match task.await {
                Ok(Ok(seg_index)) => {
                    let mut guard = completed_count.lock().await;
                    guard.insert(seg_index);
                    let json = serde_json::to_string(&*guard).unwrap_or_default();
                    let _ = tokio::fs::write(&progress_state_path, json).await;

                    let count = guard.len();
                    drop(guard);

                    let cur = total_downloaded.load(Ordering::Relaxed);
                    let _ = progress_tx
                        .send(DashProgress {
                            job_id: job_id.to_string(),
                            downloaded_bytes: cur,
                            total_bytes: cur
                                + ((total_segments.saturating_sub(count)) as u64 * 512 * 1024),
                        })
                        .await;
                }
                Ok(Err(e)) => return Err(e),
                Err(_) => return Err(DashError::Cancelled),
            }
        }

        // Stitch in order into a fresh file (never appended to one left by an earlier run: a
        // track finished before a pause used to be downloaded and appended a second time).
        // Every segment must be there; segment files go only once the track file is durable.
        let mut out_file = OpenOptions::new()
            .create(true)
            .truncate(true)
            .write(true)
            .open(dest_path)
            .await?;
        out_file.write_all(&init_data).await?;
        for idx in 0..total_segments {
            let seg_path = parts_dir.join(format!("{}.{}.seg_{}.tmp", job_id, track_tag, idx));
            let seg_bytes = tokio::fs::read(&seg_path).await.map_err(|e| {
                DashError::Parse(format!("{track_tag} segment {idx} is missing: {e}"))
            })?;
            out_file.write_all(&seg_bytes).await?;
        }
        out_file.flush().await?;
        out_file.sync_all().await?;
        let _ = tokio::fs::remove_file(&progress_state_path).await;
        for idx in 0..total_segments {
            let _ = tokio::fs::remove_file(
                parts_dir.join(format!("{}.{}.seg_{}.tmp", job_id, track_tag, idx)),
            )
            .await;
        }

        let final_size = out_file.metadata().await?.len();
        let _ = progress_tx
            .send(DashProgress {
                job_id: job_id.to_string(),
                downloaded_bytes: final_size,
                total_bytes: final_size,
            })
            .await;

        Ok(())
    }
}

/// A 2xx, and a 206 when a byte range was asked for (a 200 would be the whole resource).
fn check_status(resp: &reqwest::Response, ranged: bool, what: &str) -> Result<(), DashError> {
    let st = resp.status();
    if !st.is_success() || (ranged && st != reqwest::StatusCode::PARTIAL_CONTENT) {
        return Err(DashError::Parse(format!("{what}: HTTP {st}")));
    }
    Ok(())
}

/// Rename, or copy + remove across file systems. A failure is an error, never a silent
/// "complete" pointing at a file that is not there.
async fn move_file(from: &Path, to: &Path) -> Result<(), DashError> {
    if tokio::fs::rename(from, to).await.is_ok() {
        return Ok(());
    }
    tokio::fs::copy(from, to).await?;
    tokio::fs::remove_file(from).await?;
    Ok(())
}

/// Placeholder base for an inline manifest sent without its URL (Instagram: the extension has
/// only the MPD text). Absolute BaseURLs resolve normally; anything that resolved against the
/// placeholder was relative and cannot be fetched.
const INLINE_BASE: &str = "https://inline-manifest.invalid/";

fn parse_inline(content: &str, base_url: &str) -> Result<parser::DashManifest, DashError> {
    if !base_url.trim().is_empty() {
        return parser::parse_mpd(content, base_url).map_err(DashError::Parse);
    }
    let manifest = parser::parse_mpd(content, INLINE_BASE).map_err(DashError::Parse)?;
    let relative = manifest
        .video_representations
        .iter()
        .chain(manifest.audio_representations.iter())
        .flat_map(|r| r.init_segment.iter().chain(r.segments.iter()))
        .any(|seg| seg.url.starts_with(INLINE_BASE));
    if relative {
        return Err(DashError::Parse(
            "the inline manifest has relative segment URLs and no base URL".into(),
        ));
    }
    Ok(manifest)
}
