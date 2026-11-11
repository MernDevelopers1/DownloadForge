use aes::cipher::{block_padding::Pkcs7, BlockDecryptMut, KeyIvInit};
use download_core::engine::ProgressEvent;
use download_core::muxer::find_ffmpeg;
use download_core::segment::Segment;
use download_core::state::DownloadStatus;
use download_files::resolve_unique_path;
use download_http::{HttpClient, HttpError};
use m3u8_rs::{KeyMethod, Playlist};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Instant;
use thiserror::Error;
use tokio::fs::OpenOptions;
use tokio::io::AsyncWriteExt;
use tokio::sync::{mpsc, Semaphore};
use tokio_util::sync::CancellationToken;
use url::Url;

type Aes128CbcDec = cbc::Decryptor<aes::Aes128>;

#[derive(Error, Debug)]
pub enum HlsError {
    #[error("URL error: {0}")]
    Url(#[from] url::ParseError),
    #[error("HTTP error: {0}")]
    Http(#[from] HttpError),
    #[error("Reqwest error: {0}")]
    Reqwest(#[from] reqwest::Error),
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Playlist parse error: {0}")]
    Parse(String),
    #[error("Download was cancelled")]
    Cancelled,
    #[error("Security policy blocked URL: {0}")]
    PolicyBlocked(String),
    #[error("Decryption error: {0}")]
    Decryption(String),
    #[error("Muxer error: {0}")]
    Muxer(String),
    #[error("Invalid media playlist")]
    InvalidPlaylist,
}

#[derive(Debug, Clone)]
pub struct HlsSegmentSpec {
    pub index: usize,
    pub uri: String,
    pub duration_secs: f32,
    pub byte_range: Option<(u64, u64)>, // (offset, length)
    pub key_uri: Option<String>,
    pub iv: Option<[u8; 16]>,
}

#[derive(Debug, Clone)]
pub struct HlsPlaylistInfo {
    pub is_master: bool,
    pub selected_media_url: String,
    pub init_map_uri: Option<String>,
    pub segments: Vec<HlsSegmentSpec>,
    pub target_duration: f32,
    pub is_live: bool,
}

pub struct HlsDownloader {
    playlist_url: String,
    dest_dir: PathBuf,
    filename: String,
    headers: HashMap<String, String>,
    public_only: bool,
    max_concurrency: usize,
}

impl HlsDownloader {
    pub fn new(
        playlist_url: String,
        dest_dir: PathBuf,
        filename: String,
        headers: HashMap<String, String>,
        public_only: bool,
        max_concurrency: usize,
    ) -> Self {
        Self {
            playlist_url,
            dest_dir,
            filename,
            headers,
            public_only,
            max_concurrency: max_concurrency.clamp(1, 16),
        }
    }

    /// Fetches and resolves master/media playlist into a list of segments and encryption keys.
    pub async fn parse_manifest(
        http_client: &HttpClient,
        url_str: &str,
        headers: &HashMap<String, String>,
        public_only: bool,
    ) -> Result<HlsPlaylistInfo, HlsError> {
        let parsed_url = Url::parse(url_str)?;
        if public_only {
            http_client
                .check_public(&parsed_url)
                .await
                .map_err(|e| HlsError::PolicyBlocked(e.to_string()))?;
        }

        let raw_client = http_client.raw_client(public_only);
        let mut req_builder = raw_client.get(parsed_url.clone());
        for (k, v) in headers {
            req_builder = req_builder.header(k, v);
        }
        let resp = req_builder.send().await?;
        if !resp.status().is_success() {
            return Err(HlsError::Parse(format!(
                "Manifest returned HTTP {}",
                resp.status()
            )));
        }
        // Relative URIs resolve against the URL the playlist finally came from (redirects).
        let parsed_url = resp.url().clone();
        let bytes = resp.bytes().await?;

        match m3u8_rs::parse_playlist_res(&bytes) {
            Ok(Playlist::MasterPlaylist(master)) => {
                let best_variant = master
                    .variants
                    .iter()
                    .max_by_key(|v| v.bandwidth)
                    .ok_or_else(|| {
                        HlsError::Parse("No variants found in master playlist".to_string())
                    })?;

                let media_url = parsed_url.join(&best_variant.uri)?;
                Box::pin(Self::parse_manifest(
                    http_client,
                    media_url.as_str(),
                    headers,
                    public_only,
                ))
                .await
            }
            Ok(Playlist::MediaPlaylist(media)) => {
                let is_live = !media.end_list;
                let mut init_map_uri = None;
                let mut current_key_uri = None;
                // The key's explicit IV, if any; otherwise each segment's IV is its own media
                // sequence number (RFC 8216 §5.2). m3u8-rs attaches the key only to the first
                // segment after the tag, so this is tracked here.
                let mut explicit_iv: Option<[u8; 16]> = None;

                let mut segments = Vec::with_capacity(media.segments.len());
                let mut current_offset: u64 = 0;

                for (idx, seg) in media.segments.iter().enumerate() {
                    if let Some(ref m) = seg.map {
                        init_map_uri = Some(parsed_url.join(&m.uri)?.to_string());
                    }

                    if let Some(ref key) = seg.key {
                        if key.method == KeyMethod::AES128 {
                            if let Some(ref uri) = key.uri {
                                current_key_uri = Some(parsed_url.join(uri)?.to_string());
                            }
                            explicit_iv = match key.iv {
                                Some(ref iv_str) => {
                                    Some(parse_hex_iv(iv_str).ok_or_else(|| {
                                        HlsError::Parse(format!("bad IV {iv_str}"))
                                    })?)
                                }
                                None => None,
                            };
                        } else if key.method == KeyMethod::None {
                            current_key_uri = None;
                            explicit_iv = None;
                        } else {
                            return Err(HlsError::Parse(format!(
                                "encryption {:?} is not supported",
                                key.method
                            )));
                        }
                    }
                    let current_iv = current_key_uri.as_ref().map(|_| {
                        explicit_iv.unwrap_or_else(|| {
                            let seq = media.media_sequence + idx as u64;
                            let mut iv = [0u8; 16];
                            iv[8..16].copy_from_slice(&seq.to_be_bytes());
                            iv
                        })
                    });

                    let seg_url = parsed_url.join(&seg.uri)?.to_string();
                    let byte_range = if let Some(ref br) = seg.byte_range {
                        if br.length == 0 {
                            return Err(HlsError::Parse("empty EXT-X-BYTERANGE".into()));
                        }
                        let offset = br.offset.unwrap_or(current_offset);
                        current_offset = offset + br.length;
                        Some((offset, br.length))
                    } else {
                        None
                    };

                    segments.push(HlsSegmentSpec {
                        index: idx,
                        uri: seg_url,
                        duration_secs: seg.duration,
                        byte_range,
                        key_uri: current_key_uri.clone(),
                        iv: current_iv,
                    });
                }

                if segments.is_empty() {
                    return Err(HlsError::InvalidPlaylist);
                }
                Ok(HlsPlaylistInfo {
                    is_master: false,
                    selected_media_url: parsed_url.to_string(),
                    init_map_uri,
                    segments,
                    target_duration: media.target_duration as f32,
                    is_live,
                })
            }
            Err(e) => Err(HlsError::Parse(format!("Failed to parse M3U8: {:?}", e))),
        }
    }

    /// Executes the HLS download job with a fresh client (no proxy settings; tests).
    pub async fn execute(
        &self,
        job_id: &str,
        parts_dir: &Path,
        cancel_token: CancellationToken,
        progress_tx: mpsc::Sender<ProgressEvent>,
    ) -> Result<PathBuf, HlsError> {
        let client = HttpClient::new()?;
        self.execute_with(&client, job_id, parts_dir, cancel_token, progress_tx)
            .await
    }

    /// Executes the HLS download job through `http_client`: the engine passes its shared
    /// client, so the configured proxy and logins apply to streams too (P7-4).
    pub async fn execute_with(
        &self,
        http_client: &HttpClient,
        job_id: &str,
        parts_dir: &Path,
        cancel_token: CancellationToken,
        progress_tx: mpsc::Sender<ProgressEvent>,
    ) -> Result<PathBuf, HlsError> {
        let info = Self::parse_manifest(
            http_client,
            &self.playlist_url,
            &self.headers,
            self.public_only,
        )
        .await?;

        let clean_name = if self.filename.trim().is_empty() {
            let path_part = Url::parse(&self.playlist_url)?.path().to_string();
            let base = Path::new(&path_part)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("video.mp4");
            if base.to_lowercase().ends_with(".m3u8") {
                format!("{}.mp4", &base[..base.len() - 5])
            } else if !base.contains('.') {
                format!("{}.mp4", base)
            } else {
                base.to_string()
            }
        } else {
            let mut name = self.filename.clone();
            if name.to_lowercase().ends_with(".m3u8") {
                name = format!("{}.mp4", &name[..name.len() - 5]);
            }
            if !name.contains('.') {
                name = format!("{}.mp4", name);
            }
            name
        };

        let final_dest_path = resolve_unique_path(&self.dest_dir, &clean_name).await;
        tokio::fs::create_dir_all(parts_dir).await?;

        let raw_part_path = parts_dir.join(format!("{}.raw.ts", job_id));
        let progress_state_path = parts_dir.join(format!("{}.hls_state.json", job_id));

        let mut completed_segments: std::collections::HashSet<usize> =
            std::collections::HashSet::new();
        if progress_state_path.exists() {
            if let Ok(content) = tokio::fs::read_to_string(&progress_state_path).await {
                if let Ok(set) = serde_json::from_str::<std::collections::HashSet<usize>>(&content)
                {
                    completed_segments = set;
                }
            }
        }

        let raw_client = http_client.raw_client(self.public_only);

        let mut init_bytes = Vec::new();
        if let Some(ref init_uri) = info.init_map_uri {
            let parsed_init = Url::parse(init_uri)?;
            if self.public_only {
                http_client
                    .check_public(&parsed_init)
                    .await
                    .map_err(|e| HlsError::PolicyBlocked(e.to_string()))?;
            }

            let mut req = raw_client.get(parsed_init);
            for (k, v) in &self.headers {
                req = req.header(k, v);
            }
            let resp = req.send().await?;
            if !resp.status().is_success() {
                return Err(HlsError::Parse(format!(
                    "Failed to download EXT-X-MAP init: HTTP {}",
                    resp.status()
                )));
            }
            init_bytes = resp.bytes().await?.to_vec();
        }

        let mut keys_cache: HashMap<String, [u8; 16]> = HashMap::new();
        for seg in &info.segments {
            if let Some(ref k_uri) = seg.key_uri {
                if !keys_cache.contains_key(k_uri) {
                    let parsed_k = Url::parse(k_uri)?;
                    if self.public_only {
                        http_client
                            .check_public(&parsed_k)
                            .await
                            .map_err(|e| HlsError::PolicyBlocked(e.to_string()))?;
                    }

                    let mut req = raw_client.get(parsed_k);
                    for (k, v) in &self.headers {
                        req = req.header(k, v);
                    }
                    let resp = req.send().await?;
                    if !resp.status().is_success() {
                        return Err(HlsError::Decryption(format!(
                            "Failed to fetch AES key: HTTP {}",
                            resp.status()
                        )));
                    }
                    let key_bytes = resp.bytes().await?;
                    if key_bytes.len() != 16 {
                        return Err(HlsError::Decryption(format!(
                            "Invalid AES-128 key length: expected 16, got {}",
                            key_bytes.len()
                        )));
                    }
                    let mut key_arr = [0u8; 16];
                    key_arr.copy_from_slice(&key_bytes);
                    keys_cache.insert(k_uri.clone(), key_arr);
                }
            }
        }

        let total_segments = info.segments.len();
        let downloaded_bytes = Arc::new(AtomicU64::new(init_bytes.len() as u64));
        let completed_count = Arc::new(tokio::sync::Mutex::new(completed_segments));

        let semaphore = Arc::new(Semaphore::new(self.max_concurrency));

        let mut tasks = Vec::new();
        let start_time = Instant::now();

        for seg in info.segments.clone() {
            // A segment file exists only once it is complete (written to `.part`, then renamed),
            // so one finished just before a quit is not fetched again after the restart.
            let seg_file = parts_dir.join(format!("{}.seg_{}.tmp", job_id, seg.index));
            let is_done = {
                let mut guard = completed_count.lock().await;
                // Only a segment whose file is there is done (the state file alone is not
                // proof: its segment files may be gone).
                if seg_file.exists() {
                    guard.insert(seg.index);
                    if let Ok(m) = std::fs::metadata(&seg_file) {
                        downloaded_bytes.fetch_add(m.len(), Ordering::Relaxed);
                    }
                } else {
                    guard.remove(&seg.index);
                }
                guard.contains(&seg.index)
            };
            if is_done {
                continue;
            }

            let sem = Arc::clone(&semaphore);
            let cancel = cancel_token.clone();
            let http = raw_client.clone();
            let checker = http_client.clone();
            let seg_headers = self.headers.clone();
            let seg_key = seg
                .key_uri
                .as_ref()
                .and_then(|u| keys_cache.get(u))
                .cloned();
            let parts_dir_buf = parts_dir.to_path_buf();
            let job_id_str = job_id.to_string();
            let pub_only = self.public_only;
            let seg_bytes_counter = Arc::clone(&downloaded_bytes);

            let handle = tokio::spawn(async move {
                let _permit = sem.acquire().await.map_err(|_| HlsError::Cancelled)?;
                if cancel.is_cancelled() {
                    return Err(HlsError::Cancelled);
                }

                let seg_url = Url::parse(&seg.uri)?;
                if pub_only {
                    checker
                        .check_public(&seg_url)
                        .await
                        .map_err(|e| HlsError::PolicyBlocked(e.to_string()))?;
                }

                let mut attempts = 0;
                let mut data = loop {
                    attempts += 1;
                    if cancel.is_cancelled() {
                        return Err(HlsError::Cancelled);
                    }
                    let mut req = http.get(seg_url.clone());
                    for (k, v) in &seg_headers {
                        req = req.header(k, v);
                    }
                    if let Some((offset, len)) = seg.byte_range {
                        let end = offset + len - 1;
                        req = req.header("Range", format!("bytes={}-{}", offset, end));
                    }

                    // The request and the body race the cancel token too, not only the sleeps.
                    let sent = tokio::select! {
                        _ = cancel.cancelled() => return Err(HlsError::Cancelled),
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
                                            _ = cancel.cancelled() => return Err(HlsError::Cancelled),
                                            _ = tokio::time::sleep(delay) => continue,
                                        }
                                    }
                                }
                                return Err(HlsError::Parse(format!(
                                    "Segment HTTP error: {}",
                                    status
                                )));
                            }
                            if seg.byte_range.is_some()
                                && resp.status() != reqwest::StatusCode::PARTIAL_CONTENT
                            {
                                return Err(HlsError::Parse(format!(
                                    "the server ignored the byte range (HTTP {})",
                                    resp.status()
                                )));
                            }
                            let body = tokio::select! {
                                _ = cancel.cancelled() => return Err(HlsError::Cancelled),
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
                                            _ = cancel.cancelled() => return Err(HlsError::Cancelled),
                                            _ = tokio::time::sleep(delay) => continue,
                                        }
                                    }
                                    return Err(HlsError::Reqwest(e));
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
                                    _ = cancel.cancelled() => return Err(HlsError::Cancelled),
                                    _ = tokio::time::sleep(delay) => continue,
                                }
                            }
                            return Err(HlsError::Reqwest(e));
                        }
                    }
                };

                if let (Some(key), Some(iv)) = (seg_key, seg.iv) {
                    data = decrypt_aes_128_cbc(&data, &key, &iv)?;
                }

                let seg_path = parts_dir_buf.join(format!("{}.seg_{}.tmp", job_id_str, seg.index));
                let partial = seg_path.with_extension("tmp.part");
                tokio::fs::write(&partial, &data).await?;
                tokio::fs::rename(&partial, &seg_path).await?;
                // Progress counts bytes as segments arrive (it stayed at 0 until the end).
                seg_bytes_counter.fetch_add(data.len() as u64, Ordering::Relaxed);

                Ok::<usize, HlsError>(seg.index)
            });

            tasks.push(handle);
        }

        for task in tasks {
            if cancel_token.is_cancelled() {
                return Err(HlsError::Cancelled);
            }
            match task.await {
                Ok(Ok(seg_index)) => {
                    let mut guard = completed_count.lock().await;
                    guard.insert(seg_index);
                    let json = serde_json::to_string(&*guard).unwrap_or_default();
                    let _ = tokio::fs::write(&progress_state_path, json).await;

                    let count = guard.len();
                    drop(guard);

                    let pct = if total_segments > 0 {
                        (count as f64 / total_segments as f64) * 100.0
                    } else {
                        0.0
                    };

                    let elapsed = start_time.elapsed().as_secs_f64();
                    let bytes_so_far = downloaded_bytes.load(Ordering::Relaxed);
                    let speed = if elapsed > 0.0 {
                        (bytes_so_far as f64 / elapsed) as u64
                    } else {
                        0
                    };

                    let _ = progress_tx
                        .send(ProgressEvent {
                            job_id: job_id.to_string(),
                            total_bytes: None,
                            downloaded_bytes: bytes_so_far,
                            speed_bytes_per_sec: speed,
                            percent: pct.min(99.9),
                            status: DownloadStatus::Downloading,
                            active_connections: self.max_concurrency,
                            segments: vec![Segment {
                                index: 0,
                                start: 0,
                                end: total_segments as u64,
                                downloaded: count as u64,
                                done: count == total_segments,
                            }],
                            error_code: None,
                            error_message: None,
                            filename: Some(clean_name.clone()),
                            final_path: None,
                        })
                        .await;
                }
                Ok(Err(e)) => return Err(e),
                Err(_) => return Err(HlsError::Cancelled),
            }
        }

        // Rebuilt from scratch every time (never appended to a raw file left by an earlier run),
        // and every segment must be there. Segment files go only once the raw file is durable.
        {
            let mut raw_file = OpenOptions::new()
                .create(true)
                .truncate(true)
                .write(true)
                .open(&raw_part_path)
                .await?;
            raw_file.write_all(&init_bytes).await?;
            for seg in &info.segments {
                let seg_path = parts_dir.join(format!("{}.seg_{}.tmp", job_id, seg.index));
                let seg_bytes = tokio::fs::read(&seg_path).await.map_err(|e| {
                    HlsError::Parse(format!("segment {} is missing: {e}", seg.index))
                })?;
                raw_file.write_all(&seg_bytes).await?;
            }
            raw_file.flush().await?;
            raw_file.sync_all().await?;
        }
        let _ = tokio::fs::remove_file(&progress_state_path).await;
        for seg in &info.segments {
            let _ =
                tokio::fs::remove_file(parts_dir.join(format!("{}.seg_{}.tmp", job_id, seg.index)))
                    .await;
        }

        remux_to_mp4(&raw_part_path, &final_dest_path).await?;
        let _ = tokio::fs::remove_file(&raw_part_path).await;

        let final_size = tokio::fs::metadata(&final_dest_path).await?.len();

        let _ = progress_tx
            .send(ProgressEvent {
                job_id: job_id.to_string(),
                total_bytes: Some(final_size),
                downloaded_bytes: final_size,
                speed_bytes_per_sec: 0,
                percent: 100.0,
                status: DownloadStatus::Complete,
                active_connections: 0,
                segments: vec![],
                error_code: None,
                error_message: None,
                filename: Some(clean_name),
                final_path: Some(final_dest_path.to_string_lossy().to_string()),
            })
            .await;

        Ok(final_dest_path)
    }
}

fn parse_hex_iv(s: &str) -> Option<[u8; 16]> {
    let clean = s.strip_prefix("0x").unwrap_or(s);
    if clean.len() != 32 {
        return None;
    }
    let mut iv = [0u8; 16];
    for i in 0..16 {
        iv[i] = u8::from_str_radix(&clean[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(iv)
}

fn decrypt_aes_128_cbc(cipher: &[u8], key: &[u8; 16], iv: &[u8; 16]) -> Result<Vec<u8>, HlsError> {
    if cipher.is_empty() {
        return Ok(Vec::new());
    }
    if !cipher.len().is_multiple_of(16) {
        return Err(HlsError::Decryption(
            "Ciphertext length is not a multiple of 16".to_string(),
        ));
    }
    let mut buf = cipher.to_vec();
    let decryptor = Aes128CbcDec::new(key.into(), iv.into());
    let decrypted = decryptor
        .decrypt_padded_mut::<Pkcs7>(&mut buf)
        .map_err(|e| HlsError::Decryption(format!("PKCS7 padding error: {:?}", e)))?;
    Ok(decrypted.to_vec())
}

async fn remux_to_mp4(input: &Path, output: &Path) -> Result<(), HlsError> {
    if let Some(ffmpeg) = find_ffmpeg() {
        let status = tokio::process::Command::new(ffmpeg)
            .arg("-y")
            .arg("-nostdin")
            .arg("-v")
            .arg("error")
            .arg("-i")
            .arg(input)
            .arg("-c")
            .arg("copy")
            .arg("-bsf:a")
            .arg("aac_adtstoasc")
            .arg("-movflags")
            .arg("+faststart")
            .arg(output)
            .stdin(std::process::Stdio::null())
            .status()
            .await?;

        if status.success() && output.exists() && tokio::fs::metadata(output).await?.len() > 0 {
            return Ok(());
        }
    }

    // No ffmpeg (or it failed): keep the raw stream. Copy across file systems.
    if tokio::fs::rename(input, output).await.is_err() {
        tokio::fs::copy(input, output).await?;
        tokio::fs::remove_file(input).await?;
    }
    Ok(())
}
