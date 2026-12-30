//! DownloadForge Async Engine: Multi-connection worker coordinator and dynamic segmentation runner.
//!
//! Integrity rules (see DOCS/DownloadForge_Master_Implementation_Plan.md, Phase 0):
//! - A worker only writes bytes it has *claimed* from the chunker, bounded by its segment's
//!   current end (which shrinks when another connection splits the segment).
//! - Every ranged response is validated by `download-http` before a single byte is written.
//! - Transient failures are retried from the segment's current offset with bounded back-off.
//! - A job is reported `Complete` only after every part has the exact expected length.

use crate::dynamic_chunker::DynamicChunker;
use crate::retry::RetryPolicy;
use crate::segment::Segment;
use crate::state::DownloadStatus;
use download_files::{
    resolve_destination_path, resolve_download_filename, FileError, FileExistsPolicy, FileManager,
    PositionalWriter,
};
use download_http::{HttpClient, HttpError, ProbeInfo, RequestAuth};
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use thiserror::Error;
use tokio::sync::{mpsc, Mutex, RwLock};
use tokio::task::JoinSet;
use tokio_util::sync::CancellationToken;

/// How many times a job restarts from scratch (server ignored ranges / remote file changed).
const MAX_RESTARTS: u32 = 2;
/// Window over which transfer speed is averaged.
const SPEED_WINDOW: Duration = Duration::from_secs(3);

#[derive(Error, Debug)]
pub enum EngineError {
    #[error("HTTP error: {0}")]
    Http(#[from] HttpError),
    #[error("File error: {0}")]
    File(#[from] FileError),
    #[error("Disk I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Download was cancelled or paused")]
    Cancelled,
    #[error("Download job not found: {0}")]
    NotFound(String),
    #[error("Gave up after {attempts} retries: {message}")]
    RetriesExhausted {
        attempts: u32,
        code: String,
        message: String,
    },
    #[error("Integrity check failed: {0}")]
    Integrity(String),
    #[error("Database error: {0}")]
    Database(String),
    #[error(transparent)]
    InvalidState(#[from] crate::state::StateTransitionError),
    #[error("File already exists: {0:?}")]
    FileAlreadyExists(PathBuf),
    #[error("URL refresh mismatch: {0}")]
    RefreshMismatch(String),
    #[error("Checksum verification mismatch (expected {expected}, got {actual})")]
    ChecksumMismatch { expected: String, actual: String },
}

impl EngineError {
    /// Stable machine-readable error code for the FFI and UI.
    pub fn code(&self) -> String {
        fn io_code(e: &std::io::Error) -> String {
            match e.kind() {
                std::io::ErrorKind::StorageFull => "IO_DISK_FULL".into(),
                std::io::ErrorKind::PermissionDenied => "IO_PERMISSION".into(),
                std::io::ErrorKind::NotFound => "IO_NOT_FOUND".into(),
                _ => "IO".into(),
            }
        }
        match self {
            EngineError::Http(e) => e.code(),
            EngineError::File(FileError::Io(e)) | EngineError::Io(e) => io_code(e),
            EngineError::File(FileError::Integrity(_)) | EngineError::Integrity(_) => {
                "INTEGRITY".into()
            }
            EngineError::FileAlreadyExists(_) | EngineError::File(FileError::AlreadyExists(_)) => {
                "FILE_ALREADY_EXISTS".into()
            }
            EngineError::RefreshMismatch(_) => "REFRESH_MISMATCH".into(),
            EngineError::ChecksumMismatch { .. } => "CHECKSUM_MISMATCH".into(),
            EngineError::File(_) => "IO".into(),
            EngineError::Cancelled => "CANCELLED".into(),
            EngineError::NotFound(_) => "NOT_FOUND".into(),
            EngineError::RetriesExhausted { code, .. } => code.clone(),
            EngineError::Database(_) => "ENGINE_DB".into(),
            EngineError::InvalidState(_) => "INVALID_STATE".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProgressEvent {
    pub job_id: String,
    pub total_bytes: Option<u64>,
    pub downloaded_bytes: u64,
    pub speed_bytes_per_sec: u64,
    pub percent: f64,
    pub status: DownloadStatus,
    pub active_connections: usize,
    pub segments: Vec<Segment>,
    #[serde(default)]
    pub error_code: Option<String>,
    #[serde(default)]
    pub error_message: Option<String>,
    #[serde(default)]
    pub filename: Option<String>,
    /// Set on the `Complete` event only: where the finished file was written (after the
    /// file-exists policy, so it may differ from `directory/filename`).
    #[serde(default)]
    pub final_path: Option<String>,
}

#[derive(Debug, Clone)]
pub struct DownloadJob {
    pub id: String,
    pub parent_id: Option<String>,
    pub url: String,
    pub filename: String,
    pub directory: PathBuf,
    pub total_bytes: Option<u64>,
    pub status: DownloadStatus,
    pub validator: Option<String>,
    /// Whether the server honours byte ranges (enables multi-connection and mid-file resume).
    pub ranges: bool,
    pub chunker: DynamicChunker,
    pub auth: Option<RequestAuth>,
    pub speed_limit: u64,
    pub limiter: Arc<crate::limiter::RateLimiter>,
    pub expected_checksum: Option<download_files::ExpectedChecksum>,
    /// Per-job override of the engine's file-exists policy (set when the user already answered
    /// the `Ask` prompt before the download started). `None` uses the engine-wide policy.
    pub file_exists_policy: Option<FileExistsPolicy>,
}

/// Metadata and state for a job recovered across restarts.
#[derive(Debug, Clone)]
pub struct RecoveredJob {
    pub job: DownloadJob,
    pub kind: download_storage::DownloadKind,
    pub error_code: Option<String>,
    pub error_message: Option<String>,
    pub final_path: Option<PathBuf>,
}

/// Tunables for the transfer engine.
#[derive(Debug, Clone)]
pub struct EngineConfig {
    /// A connection that delivers no bytes for this long is treated as stalled and retried.
    pub idle_timeout: Duration,
    pub retry: RetryPolicy,
    /// Minimum interval between progress events per job.
    pub progress_interval: Duration,
    /// Maximum simultaneous connections to the same host/server across all jobs (0 = unlimited).
    pub max_connections_per_host: usize,
    /// Action to take when target file already exists in the destination folder.
    pub file_exists_policy: FileExistsPolicy,
    /// Largest byte range asked for in one request (None = the whole segment). YouTube's media
    /// servers (googlevideo.com) always get 10 MiB: they pace one long range to playback speed.
    pub max_request_bytes: Option<u64>,
}

/// yt-dlp's `http_chunk_size` for YouTube.
const GOOGLEVIDEO_MAX_REQUEST: u64 = 10 * 1024 * 1024;

fn request_cap(config: &EngineConfig, url: &str) -> Option<u64> {
    config.max_request_bytes.filter(|c| *c > 0).or_else(|| {
        let host = url::Url::parse(url).ok()?.host_str()?.to_ascii_lowercase();
        (host == "googlevideo.com" || host.ends_with(".googlevideo.com"))
            .then_some(GOOGLEVIDEO_MAX_REQUEST)
    })
}

impl Default for EngineConfig {
    fn default() -> Self {
        Self {
            idle_timeout: Duration::from_secs(30),
            retry: RetryPolicy::default(),
            progress_interval: Duration::from_millis(200),
            max_connections_per_host: 32,
            file_exists_policy: FileExistsPolicy::Rename,
            max_request_bytes: None,
        }
    }
}

#[derive(Clone)]
pub struct DownloadEngine {
    http_client: HttpClient,
    file_manager: FileManager,
    jobs: Arc<RwLock<Vec<DownloadJob>>>,
    /// Read at the start of every transfer pass, so runtime changes apply to the next pass.
    config: Arc<std::sync::RwLock<EngineConfig>>,
    store: Option<crate::persist::JobStoreHandle>,
    global_limiter: Arc<crate::limiter::RateLimiter>,
    host_limiter: Arc<crate::host_limiter::HostLimiter>,
    file_exists_policy: Arc<std::sync::atomic::AtomicU8>,
    post_download: Arc<std::sync::RwLock<crate::hooks::PostDownloadConfig>>,
}

fn policy_to_u8(p: FileExistsPolicy) -> u8 {
    match p {
        FileExistsPolicy::Rename => 0,
        FileExistsPolicy::Overwrite => 1,
        FileExistsPolicy::Ask => 2,
    }
}

fn u8_to_policy(u: u8) -> FileExistsPolicy {
    match u {
        1 => FileExistsPolicy::Overwrite,
        2 => FileExistsPolicy::Ask,
        _ => FileExistsPolicy::Rename,
    }
}

/// Why a single transfer pass stopped without completing.
enum Failure {
    /// The job must start over from byte 0 (server ignored ranges or the file changed).
    Restart(HttpError),
    Fatal(EngineError),
}

/// State shared by all workers of one transfer pass.
struct Transfer {
    job_id: String,
    url: String,
    host: String,
    validator: Option<String>,
    auth: Option<RequestAuth>,
    ranges: bool,
    http: HttpClient,
    fm: FileManager,
    writer: PositionalWriter,
    /// Held shared by a worker from `claim` until its `write_at` returns; taken exclusively by the
    /// reporter to snapshot progress that is fully written. Order: `write_gate` before `chunker`.
    write_gate: RwLock<()>,
    chunker: Mutex<DynamicChunker>,
    /// Segments currently assigned to a worker. Only mutated while `chunker` is locked.
    owned: std::sync::Mutex<HashSet<usize>>,
    /// Bytes written during this pass (excludes resumed bytes) — drives the speed meter.
    session_bytes: AtomicU64,
    active: AtomicUsize,
    config: EngineConfig,
    token: CancellationToken,
    store: Option<crate::persist::JobStoreHandle>,
    progress_tx: mpsc::Sender<ProgressEvent>,
    job_limiter: Arc<crate::limiter::RateLimiter>,
    global_limiter: Arc<crate::limiter::RateLimiter>,
    host_limiter: Arc<crate::host_limiter::HostLimiter>,
}

enum StreamEnd {
    Complete,
    /// A capped request delivered all it asked for; the segment continues with the next range.
    ChunkDone,
    Cancelled,
    Interrupted {
        progressed: bool,
        err: HttpError,
    },
}

impl DownloadEngine {
    pub fn new<P: Into<PathBuf>>(parts_dir: P) -> Result<Self, EngineError> {
        Self::with_config(parts_dir, EngineConfig::default())
    }

    pub fn with_config<P: Into<PathBuf>>(
        parts_dir: P,
        config: EngineConfig,
    ) -> Result<Self, EngineError> {
        let host_limit = config.max_connections_per_host;
        let policy_u8 = policy_to_u8(config.file_exists_policy);
        Ok(Self {
            http_client: HttpClient::new()?,
            file_manager: FileManager::new(parts_dir),
            jobs: Arc::new(RwLock::new(Vec::new())),
            config: Arc::new(std::sync::RwLock::new(config)),
            store: None,
            global_limiter: Arc::new(crate::limiter::RateLimiter::new(0)),
            host_limiter: Arc::new(crate::host_limiter::HostLimiter::new(host_limit)),
            file_exists_policy: Arc::new(std::sync::atomic::AtomicU8::new(policy_u8)),
            post_download: Arc::new(std::sync::RwLock::new(Default::default())),
        })
    }

    fn config(&self) -> EngineConfig {
        self.config
            .read()
            .unwrap_or_else(|p| p.into_inner())
            .clone()
    }

    /// A connection that delivers no bytes for this long is treated as stalled and retried.
    /// Applies from the next transfer pass.
    /// The engine's HTTP clients (shared by clones; see `HttpClient::set_proxy`).
    pub fn http_client(&self) -> HttpClient {
        self.http_client.clone()
    }

    pub fn set_idle_timeout(&self, timeout: Duration) {
        let mut c = self.config.write().unwrap_or_else(|p| p.into_inner());
        c.idle_timeout = timeout.max(Duration::from_secs(1));
    }

    pub fn idle_timeout(&self) -> Duration {
        self.config().idle_timeout
    }

    /// Retries per segment without progress before the job fails. Applies from the next pass.
    pub fn set_max_retries(&self, attempts: u32) {
        let mut c = self.config.write().unwrap_or_else(|p| p.into_inner());
        c.retry.max_attempts = attempts;
    }

    pub fn max_retries(&self) -> u32 {
        self.config().retry.max_attempts
    }

    pub fn set_file_exists_policy(&self, policy: FileExistsPolicy) {
        self.file_exists_policy
            .store(policy_to_u8(policy), Ordering::SeqCst);
    }

    pub fn file_exists_policy(&self) -> FileExistsPolicy {
        u8_to_policy(self.file_exists_policy.load(Ordering::Relaxed))
    }

    pub async fn find_active_job_by_url(&self, url: &str) -> Option<String> {
        let jobs = self.jobs.read().await;
        jobs.iter()
            .find(|j| j.url == url && j.status.is_active())
            .map(|j| j.id.clone())
    }

    /// Replaces the post-download actions (open file/folder, antivirus) run after `Complete`.
    pub fn set_post_download_config(&self, config: crate::hooks::PostDownloadConfig) {
        *self
            .post_download
            .write()
            .unwrap_or_else(|p| p.into_inner()) = config;
    }

    pub fn post_download_config(&self) -> crate::hooks::PostDownloadConfig {
        self.post_download
            .read()
            .unwrap_or_else(|p| p.into_inner())
            .clone()
    }

    /// Runs the configured post-download actions for a finished file, off the async runtime.
    /// Only ever called for a file that reached `Complete`; failures are logged, never fatal.
    pub async fn run_post_download_hooks(&self, path: &std::path::Path) {
        let config = self.post_download_config();
        if !config.is_enabled() {
            return;
        }
        let path = path.to_path_buf();
        let res = tokio::task::spawn_blocking(move || {
            crate::hooks::execute_post_download_hooks(&path, &config)
        })
        .await;
        match res {
            Ok(Ok(())) => {}
            Ok(Err(e)) => {
                tracing::error!("[DownloadForge Engine] post-download action failed: {e}")
            }
            Err(e) => tracing::error!("[DownloadForge Engine] post-download action panicked: {e}"),
        }
    }

    pub fn set_max_connections_per_host(&self, limit: usize) {
        self.host_limiter.set_limit(limit);
    }

    pub fn max_connections_per_host(&self) -> usize {
        self.host_limiter.get_limit()
    }

    pub fn with_store(mut self, store: crate::persist::JobStoreHandle) -> Self {
        self.store = Some(store);
        self
    }

    pub fn store(&self) -> Option<&crate::persist::JobStoreHandle> {
        self.store.as_ref()
    }

    /// Loads persisted download jobs and their segment states across app restarts and crashes.
    ///
    /// Reconciles on-disk part files against recorded segment bytes, rewinds segments if files
    /// were truncated or corrupted, and resets any in-flight transfer state to `Paused`.
    pub async fn recover<P: AsRef<Path>>(
        &self,
        db_path: P,
    ) -> Result<Vec<RecoveredJob>, EngineError> {
        let storage = download_storage::Storage::open(db_path)
            .map_err(|e| EngineError::Database(e.to_string()))?;
        let all_rows = storage
            .load_all()
            .map_err(|e| EngineError::Database(e.to_string()))?;

        let mut recovered = Vec::new();
        let mut jobs_guard = self.jobs.write().await;

        for (record, seg_records) in all_rows {
            let mut status = match record.status.as_str() {
                "downloading" | "probing" | "assembling" => DownloadStatus::Paused,
                other => DownloadStatus::from_str_opt(other).unwrap_or(DownloadStatus::Paused),
            };

            let mut error_code = record.error_code.clone();
            let mut error_message = record.error_message.clone();

            // D4. SABR jobs are not resumable after a restart (their session expires).
            // Load them as Error with code SESSION_EXPIRED.
            if record.kind == download_storage::DownloadKind::Sabr {
                status = DownloadStatus::Error;
                error_code = Some("SESSION_EXPIRED".to_string());
                error_message = Some("YouTube SABR session expired across restart".to_string());
            }

            let has_data_part = self.file_manager.data_part_path(&record.id).exists();
            let data_part_len = if has_data_part {
                self.file_manager
                    .data_part_len(&record.id)
                    .await
                    .unwrap_or(0)
            } else {
                0
            };

            // Reconstruct segments and reconcile with on-disk files
            let mut segments = Vec::new();
            for s in &seg_records {
                let mut seg = Segment::new(s.idx as usize, s.start, s.end);
                seg.downloaded = s.downloaded;
                seg.done = s.done;

                if has_data_part {
                    if data_part_len < seg.start + seg.downloaded {
                        seg.downloaded = data_part_len.saturating_sub(seg.start);
                        seg.done = false;
                    }
                } else {
                    // Legacy part file reconciliation:
                    let on_disk = self.file_manager.part_len(&record.id, seg.index).await?;
                    if on_disk < seg.downloaded {
                        seg.downloaded = on_disk;
                        seg.done = false;
                    } else if on_disk > seg.downloaded {
                        let _ = self
                            .file_manager
                            .truncate_part(&record.id, seg.index, seg.downloaded)
                            .await;
                    }
                }
                segments.push(seg);
            }

            let mut chunker = if record.ranges && record.total_bytes.is_some() {
                DynamicChunker::new(
                    record.total_bytes,
                    record.connections as usize,
                    record.connections as usize,
                )
            } else {
                DynamicChunker::new(record.total_bytes, 1, 1)
            };

            if !segments.is_empty() {
                chunker.segments = segments;
            }

            // Parse safe headers into RequestAuth
            let mut custom_headers = HashMap::new();
            if let Ok(parsed) =
                serde_json::from_str::<HashMap<String, String>>(&record.safe_headers_json)
            {
                custom_headers = parsed;
            }
            let auth = if !custom_headers.is_empty() || record.public_only {
                Some(RequestAuth {
                    username: None,
                    password: None,
                    custom_headers,
                    public_only: record.public_only,
                    allow_unencrypted_basic: false,
                })
            } else {
                None
            };

            let job = DownloadJob {
                id: record.id.clone(),
                parent_id: record.parent_id.clone(),
                url: record.url.clone(),
                filename: record.filename.clone(),
                directory: PathBuf::from(record.directory.clone()),
                total_bytes: record.total_bytes,
                status,
                validator: record.validator.clone(),
                ranges: record.ranges,
                chunker,
                auth,
                speed_limit: record.speed_limit,
                limiter: Arc::new(crate::limiter::RateLimiter::new(record.speed_limit)),
                expected_checksum: None,
                file_exists_policy: record.file_exists_policy.as_deref().and_then(|s| match s {
                    "rename" => Some(FileExistsPolicy::Rename),
                    "overwrite" => Some(FileExistsPolicy::Overwrite),
                    "ask" => Some(FileExistsPolicy::Ask),
                    _ => None,
                }),
            };

            // If status changed or SABR expired, update store
            if let Some(store) = &self.store {
                let mut snap = crate::persist::JobSnapshot::from_job(&job);
                snap.kind = record.kind;
                snap.status = status;
                snap.error_code = error_code.clone();
                snap.error_message = error_message.clone();
                snap.final_path = record.final_path.as_ref().map(PathBuf::from);
                store.upsert(snap);
                store.replace_segments(job.id.clone(), job.chunker.segments.clone());
            }

            if record.kind == download_storage::DownloadKind::Plain {
                jobs_guard.retain(|j| j.id != job.id);
                jobs_guard.push(job.clone());
            }

            recovered.push(RecoveredJob {
                job,
                kind: record.kind,
                error_code,
                error_message,
                final_path: record.final_path.map(PathBuf::from),
            });
        }

        Ok(recovered)
    }

    pub fn file_manager(&self) -> &FileManager {
        &self.file_manager
    }

    pub async fn job_count(&self) -> usize {
        self.jobs.read().await.len()
    }

    /// Retrieves a cloned snapshot of a download job if it exists.
    pub async fn get_job(&self, job_id: &str) -> Option<DownloadJob> {
        let jobs_guard = self.jobs.read().await;
        jobs_guard.iter().find(|j| j.id == job_id).cloned()
    }

    /// The only way a job's status changes (P2-2): every change is checked by
    /// [`crate::state::transition`], and a forbidden one is rejected without changing anything.
    async fn set_status(&self, job_id: &str, to: DownloadStatus) -> Result<(), EngineError> {
        let mut jobs = self.jobs.write().await;
        let job = jobs
            .iter_mut()
            .find(|j| j.id == job_id)
            .ok_or_else(|| EngineError::NotFound(job_id.to_string()))?;
        crate::state::transition(job.status, to)?;
        job.status = to;
        Ok(())
    }

    /// `set_status` for paths that are already failing or stopping: an illegal transition here
    /// is an engine bug, so it is logged (and fails debug builds) instead of masking the cause.
    async fn force_status(&self, job_id: &str, to: DownloadStatus) {
        if let Err(e) = self.set_status(job_id, to).await {
            tracing::error!("[DownloadForge Engine] job {job_id}: {e}");
            debug_assert!(matches!(e, EngineError::NotFound(_)), "{e}");
        }
    }

    async fn update_job(&self, job_id: &str, f: impl FnOnce(&mut DownloadJob)) {
        if let Some(j) = self.jobs.write().await.iter_mut().find(|j| j.id == job_id) {
            f(j);
        }
    }

    /// Sets the global speed limit across all active downloads in KB/s. Pass 0 for unlimited.
    pub fn set_global_speed_limit(&self, kbps: u64) {
        self.global_limiter.set_limit(kbps);
    }

    /// Returns the current global speed limit in KB/s (0 = unlimited).
    pub fn global_speed_limit(&self) -> u64 {
        self.global_limiter.limit()
    }

    /// Sets the speed limit for a specific download job in KB/s. Pass 0 for unlimited.
    pub async fn set_job_speed_limit(&self, job_id: &str, kbps: u64) -> bool {
        let mut jobs = self.jobs.write().await;
        if let Some(j) = jobs.iter_mut().find(|j| j.id == job_id) {
            j.speed_limit = kbps;
            j.limiter.set_limit(kbps);
            true
        } else {
            false
        }
    }

    /// Overrides the file-exists policy for one job (`None` returns it to the engine-wide policy).
    /// Returns false when the job does not exist.
    pub async fn set_job_file_exists_policy(
        &self,
        job_id: &str,
        policy: Option<FileExistsPolicy>,
    ) -> bool {
        let mut jobs = self.jobs.write().await;
        if let Some(j) = jobs.iter_mut().find(|j| j.id == job_id) {
            j.file_exists_policy = policy;
            true
        } else {
            false
        }
    }

    /// Returns the speed limit for a specific download job in KB/s (None if job not found).
    pub async fn get_job_speed_limit(&self, job_id: &str) -> Option<u64> {
        let jobs = self.jobs.read().await;
        jobs.iter().find(|j| j.id == job_id).map(|j| j.speed_limit)
    }

    /// Sets the expected cryptographic checksum for a download job.
    pub async fn set_job_checksum(
        &self,
        job_id: &str,
        checksum: download_files::ExpectedChecksum,
    ) -> Result<(), EngineError> {
        let mut jobs = self.jobs.write().await;
        let job = jobs
            .iter_mut()
            .find(|j| j.id == job_id)
            .ok_or_else(|| EngineError::NotFound(job_id.to_string()))?;
        job.expected_checksum = Some(checksum);
        Ok(())
    }

    /// Resets a completed job for redownload when remote content/validator changes (P5-5 synchronization queue).
    pub async fn restart_job_for_sync(
        &self,
        job_id: &str,
        probe: &download_http::ProbeInfo,
    ) -> Result<bool, EngineError> {
        let _ = self.file_manager.cleanup_job_parts(job_id).await;
        self.set_status(job_id, DownloadStatus::Queued).await?;
        let mut jobs = self.jobs.write().await;
        if let Some(j) = jobs.iter_mut().find(|j| j.id == job_id) {
            j.total_bytes = probe.total_bytes;
            j.validator = probe.validator.clone();
            j.ranges = probe.ranges && probe.total_bytes.is_some();
            let conns = j.chunker.max_connections;
            j.chunker = Self::chunker_for(probe, conns);
            // Synchronizing updates the same file; the rename policy would leave "name (1).ext".
            j.file_exists_policy = Some(FileExistsPolicy::Overwrite);
            if let Some(store) = &self.store {
                store.upsert(crate::persist::JobSnapshot::from_job(j));
                store.replace_segments(j.id.clone(), j.chunker.segments.clone());
                store.flush().await;
            }
            Ok(true)
        } else {
            Ok(false)
        }
    }

    /// Prepares a new download job by probing the URL for Range support and Content-Length.
    pub async fn prepare_job(
        &self,
        id: &str,
        url: &str,
        filename: &str,
        directory: PathBuf,
        connections: usize,
    ) -> Result<DownloadJob, EngineError> {
        self.prepare_job_with_auth(id, url, filename, directory, connections, None)
            .await
    }

    /// Probes with the same transient-retry policy used for transfers.
    async fn probe_with_retry(
        &self,
        url: &str,
        auth: Option<&RequestAuth>,
    ) -> Result<ProbeInfo, EngineError> {
        let mut attempt = 0;
        loop {
            match self.http_client.probe_with_auth(url, auth).await {
                Ok(p) => return Ok(p),
                Err(e) if e.is_transient() => {
                    attempt += 1;
                    match self.config().retry.delay(attempt, e.retry_after()) {
                        Some(d) if attempt <= 3 => tokio::time::sleep(d).await,
                        _ => return Err(e.into()),
                    }
                }
                Err(e) => return Err(e.into()),
            }
        }
    }

    fn chunker_for(probe: &ProbeInfo, connections: usize) -> DynamicChunker {
        if probe.ranges && probe.total_bytes.is_some() {
            DynamicChunker::new(probe.total_bytes, connections, connections)
        } else {
            DynamicChunker::new(probe.total_bytes, 1, 1)
        }
    }

    /// Prepares a new download job with optional authentication credentials.
    pub async fn prepare_job_with_auth(
        &self,
        id: &str,
        url: &str,
        filename: &str,
        directory: PathBuf,
        connections: usize,
        auth: Option<RequestAuth>,
    ) -> Result<DownloadJob, EngineError> {
        self.prepare_job_with_parent_auth(id, None, url, filename, directory, connections, auth)
            .await
    }

    /// Prepares a new download job with optional parent_id (for adaptive child jobs) and authentication.
    #[allow(clippy::too_many_arguments)]
    pub async fn prepare_job_with_parent_auth(
        &self,
        id: &str,
        parent_id: Option<String>,
        url: &str,
        filename: &str,
        directory: PathBuf,
        connections: usize,
        auth: Option<RequestAuth>,
    ) -> Result<DownloadJob, EngineError> {
        let probe = self.probe_with_retry(url, auth.as_ref()).await?;
        let resolved_filename = resolve_download_filename(
            filename,
            probe.content_disposition.as_deref(),
            &probe.final_url,
            probe.content_type.as_deref(),
        );
        let job = DownloadJob {
            id: id.to_string(),
            parent_id,
            url: url.to_string(),
            filename: resolved_filename,
            directory,
            total_bytes: probe.total_bytes,
            status: DownloadStatus::Queued,
            validator: probe.validator.clone(),
            ranges: probe.ranges && probe.total_bytes.is_some(),
            chunker: Self::chunker_for(&probe, connections),
            auth,
            speed_limit: 0,
            limiter: Arc::new(crate::limiter::RateLimiter::new(0)),
            expected_checksum: None,
            file_exists_policy: None,
        };

        let mut jobs = self.jobs.write().await;
        jobs.retain(|j| j.id != id); // re-preparing an id replaces the stale record
        jobs.push(job.clone());

        if let Some(store) = &self.store {
            store.upsert(crate::persist::JobSnapshot::from_job(&job));
            store.replace_segments(job.id.clone(), job.chunker.segments.clone());
        }

        Ok(job)
    }

    /// Forgets a job and deletes its partial data. The caller must ensure it is not running.
    pub async fn remove_job(&self, job_id: &str) -> Result<bool, EngineError> {
        let existed = {
            let mut jobs = self.jobs.write().await;
            let before = jobs.len();
            jobs.retain(|j| j.id != job_id);
            jobs.len() != before
        };
        self.file_manager.cleanup_job_parts(job_id).await?;
        if let Some(store) = &self.store {
            store.delete(job_id.to_string());
            // The caller can immediately list jobs through another SQLite connection.
            store.flush().await;
        }
        Ok(existed)
    }

    /// Updates the URL and authentication credentials for an existing job (e.g. after address refresh).
    pub async fn refresh_job_url(
        &self,
        job_id: &str,
        new_url: &str,
        auth: Option<RequestAuth>,
    ) -> Result<(), EngineError> {
        let status = self
            .get_job(job_id)
            .await
            .ok_or_else(|| EngineError::NotFound(job_id.to_string()))?
            .status;
        // Only an idle job can change address: a running transfer still uses the old URL, and a
        // finished one has nothing left to fetch.
        if !matches!(
            status,
            DownloadStatus::Queued
                | DownloadStatus::Paused
                | DownloadStatus::Error
                | DownloadStatus::Cancelled
        ) {
            return Err(EngineError::InvalidState(
                crate::state::StateTransitionError {
                    from: status,
                    to: DownloadStatus::Queued,
                },
            ));
        }
        // `Queued` = prepared and idle, the same state as a job added without starting it.
        self.set_status(job_id, DownloadStatus::Queued).await?;
        let snap = {
            let mut jobs = self.jobs.write().await;
            let job = jobs
                .iter_mut()
                .find(|j| j.id == job_id)
                .ok_or_else(|| EngineError::NotFound(job_id.to_string()))?;
            job.url = new_url.to_string();
            job.auth = auth;
            crate::persist::JobSnapshot::from_job(job)
        };
        if let Some(store) = &self.store {
            store.clear_job_error(job_id);
            store.upsert(snap);
        }
        Ok(())
    }

    fn event(
        job: &DownloadJob,
        chunker: &DynamicChunker,
        status: DownloadStatus,
        speed: u64,
        active: usize,
    ) -> ProgressEvent {
        let downloaded = chunker.total_downloaded();
        let percent = match job.total_bytes {
            Some(0) if status == DownloadStatus::Complete => 100.0,
            Some(t) if t > 0 => downloaded as f64 / t as f64 * 100.0,
            _ => 0.0,
        };
        ProgressEvent {
            job_id: job.id.clone(),
            total_bytes: job.total_bytes,
            downloaded_bytes: downloaded,
            speed_bytes_per_sec: speed,
            percent,
            status,
            active_connections: active,
            segments: chunker.segments.clone(),
            error_code: None,
            error_message: None,
            filename: Some(job.filename.clone()),
            final_path: None,
        }
    }

    /// Executes the multi-connection download pipeline with real-time dynamic chunk re-splitting.
    ///
    /// Returns `Err(EngineError::Cancelled)` **only** when `cancel_token` was cancelled (pause/stop);
    /// progress is kept so a later call resumes. Every other error is a real failure.
    pub async fn start_download(
        &self,
        job_id: &str,
        cancel_token: CancellationToken,
        progress_tx: mpsc::Sender<ProgressEvent>,
    ) -> Result<PathBuf, EngineError> {
        let mut job = self
            .get_job(job_id)
            .await
            .ok_or_else(|| EngineError::NotFound(job_id.to_string()))?;
        // Rejects starting a job that is Complete or Removed (state machine, P2-2).
        self.set_status(job_id, DownloadStatus::Downloading).await?;
        job.status = DownloadStatus::Downloading;
        self.file_manager.ensure_job_dir(&job.id).await?;
        let _ = progress_tx
            .send(Self::event(
                &job,
                &job.chunker,
                DownloadStatus::Downloading,
                0,
                0,
            ))
            .await;
        if let Some(store) = &self.store {
            // A new attempt starts clean; a failure from an earlier attempt must not block it.
            store.clear_job_error(&job.id);
            store.register_sink(&job.id, progress_tx.clone());
            let mut snap = crate::persist::JobSnapshot::from_job(&job);
            snap.status = DownloadStatus::Downloading;
            store.upsert(snap);
            store.flush().await;
            if let Some(err) = store.get_job_error(&job.id) {
                self.force_status(job_id, DownloadStatus::Error).await;
                store.unregister_sink(&job.id);
                return Err(EngineError::Database(err));
            }
        }

        let mut restarts = 0;
        loop {
            let (outcome, chunker) = self.run_transfer(&job, &cancel_token, &progress_tx).await;
            job.chunker = chunker;
            let snapshot = job.chunker.clone();
            self.update_job(job_id, |j| j.chunker = snapshot).await;

            if let Some(store) = &self.store {
                if let Some(err) = store.get_job_error(&job.id) {
                    self.force_status(job_id, DownloadStatus::Error).await;
                    store.unregister_sink(&job.id);
                    return Err(EngineError::Database(err));
                }
            }

            if cancel_token.is_cancelled() {
                self.force_status(job_id, DownloadStatus::Paused).await;
                if let Some(store) = &self.store {
                    let mut snap = crate::persist::JobSnapshot::from_job(&job);
                    snap.status = DownloadStatus::Paused;
                    store.upsert(snap);
                    store.replace_segments(job.id.clone(), job.chunker.segments.clone());
                    store.unregister_sink(&job.id);
                }
                let _ = progress_tx
                    .send(Self::event(
                        &job,
                        &job.chunker,
                        DownloadStatus::Paused,
                        0,
                        0,
                    ))
                    .await;
                return Err(EngineError::Cancelled);
            }

            let failure = match outcome {
                Ok(()) => break,
                Err(Failure::Restart(reason)) if restarts < MAX_RESTARTS => {
                    restarts += 1;
                    if let Err(e) = self.restart_job(&mut job, &reason).await {
                        e
                    } else {
                        continue;
                    }
                }
                Err(Failure::Restart(reason)) => EngineError::Http(reason),
                Err(Failure::Fatal(e)) => e,
            };
            self.force_status(job_id, DownloadStatus::Error).await;
            if let Some(store) = &self.store {
                let mut snap = crate::persist::JobSnapshot::from_job(&job);
                snap.status = DownloadStatus::Error;
                snap.error_code = Some(failure.code());
                snap.error_message = Some(failure.to_string());
                store.upsert(snap);
                store.replace_segments(job.id.clone(), job.chunker.segments.clone());
                store.unregister_sink(&job.id);
            }
            let _ = progress_tx
                .send(Self::event(&job, &job.chunker, DownloadStatus::Error, 0, 0))
                .await;
            return Err(failure);
        }

        let result = self.finalize(&job, &progress_tx).await;
        if let Some(store) = &self.store {
            store.unregister_sink(&job.id);
        }
        if let Err(EngineError::ChecksumMismatch { .. }) = &result {
            // The assembled file was wrong and has been deleted. Re-plan from byte 0 so that
            // starting the job again downloads it afresh instead of failing on missing parts.
            let _ = self.file_manager.cleanup_job_parts(&job.id).await;
            let _ = self.file_manager.ensure_job_dir(&job.id).await;
            let conns = job.chunker.max_connections;
            job.chunker = if job.ranges {
                DynamicChunker::new(job.total_bytes, conns, conns)
            } else {
                DynamicChunker::new(job.total_bytes, 1, 1)
            };
            let fresh = job.chunker.clone();
            self.update_job(job_id, |j| j.chunker = fresh).await;
        }
        if let Err(ref e) = result {
            self.force_status(job_id, DownloadStatus::Error).await;
            if let Some(store) = &self.store {
                let mut snap = crate::persist::JobSnapshot::from_job(&job);
                snap.status = DownloadStatus::Error;
                snap.error_code = Some(e.code());
                snap.error_message = Some(e.to_string());
                store.upsert(snap);
                store.replace_segments(job.id.clone(), job.chunker.segments.clone());
            }
            let _ = progress_tx
                .send(Self::event(&job, &job.chunker, DownloadStatus::Error, 0, 0))
                .await;
        }
        // Post-download actions run only for a finished stand-alone file. Adaptive tracks
        // (`parent_id` set) are intermediate; the caller runs the hooks on the muxed output.
        if let Ok(ref path) = result {
            if job.parent_id.is_none() {
                self.run_post_download_hooks(path).await;
            }
        }
        result
    }

    /// Discards all partial data and re-plans the job after a range/validator failure.
    async fn restart_job(
        &self,
        job: &mut DownloadJob,
        reason: &HttpError,
    ) -> Result<(), EngineError> {
        tracing::warn!(
            "[DownloadForge Engine] job {} restarting from byte 0: {}",
            job.id,
            reason
        );
        self.file_manager.cleanup_job_parts(&job.id).await?;
        self.file_manager.ensure_job_dir(&job.id).await?;
        match reason {
            HttpError::RemoteChanged => {
                let probe = self.probe_with_retry(&job.url, job.auth.as_ref()).await?;
                let conns = job.chunker.max_connections;
                job.total_bytes = probe.total_bytes;
                job.validator = probe.validator.clone();
                job.ranges = probe.ranges && probe.total_bytes.is_some();
                job.chunker = Self::chunker_for(&probe, conns);
            }
            _ => {
                // The server cannot serve partial content: fall back to one connection from byte 0.
                job.ranges = false;
                job.chunker = DynamicChunker::new(job.total_bytes, 1, 1);
            }
        }
        let updated = job.clone();
        self.update_job(&job.id, |j| *j = updated).await;
        Ok(())
    }

    /// Verifies part lengths, assembles atomically and emits `Complete`.
    async fn finalize(
        &self,
        job: &DownloadJob,
        progress_tx: &mpsc::Sender<ProgressEvent>,
    ) -> Result<PathBuf, EngineError> {
        let chunker = &job.chunker;
        if !chunker.is_all_done() {
            return Err(EngineError::Integrity(format!(
                "transfer ended with {} of {:?} bytes",
                chunker.total_downloaded(),
                job.total_bytes
            )));
        }
        self.set_status(&job.id, DownloadStatus::Assembling).await?;
        let _ = progress_tx
            .send(Self::event(job, chunker, DownloadStatus::Assembling, 0, 0))
            .await;

        let policy = job
            .file_exists_policy
            .unwrap_or_else(|| self.file_exists_policy());
        let final_path = resolve_destination_path(&job.directory, &job.filename, policy).await?;
        if let Some(parent) = final_path.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }

        // A checksum failure must discard only the new bytes. Stage overwrites
        // on the destination volume, so publishing requires a single rename.
        let staging = if matches!(policy, FileExistsPolicy::Overwrite) {
            let parent = job.directory.clone();
            Some(
                tokio::task::spawn_blocking(move || {
                    tempfile::Builder::new()
                        .prefix(".df-replace-")
                        .tempdir_in(parent)
                })
                .await
                .map_err(std::io::Error::other)??,
            )
        } else {
            None
        };
        let dest_path = match &staging {
            Some(dir) => dir.path().join("verified-output"),
            None => final_path.clone(),
        };

        let written = if self.file_manager.data_part_path(&job.id).exists() {
            self.file_manager
                .finalize_data_file(&job.id, &dest_path, job.total_bytes)
                .await?
        } else {
            let mut ordered: Vec<&Segment> = chunker.segments.iter().collect();
            ordered.sort_by_key(|s| s.start);
            let parts: Vec<(usize, u64)> =
                ordered.iter().map(|s| (s.index, s.downloaded)).collect();
            self.file_manager
                .assemble_parts_checked(&job.id, &parts, &dest_path)
                .await?
        };
        self.set_status(&job.id, DownloadStatus::Verifying).await?;
        let _ = progress_tx
            .send(Self::event(job, chunker, DownloadStatus::Verifying, 0, 0))
            .await;
        if let Some(total) = job.total_bytes {
            if written != total {
                let _ = tokio::fs::remove_file(&dest_path).await;
                return Err(EngineError::Integrity(format!(
                    "assembled {} bytes, expected {}",
                    written, total
                )));
            }
        } else if written == 0 {
            let _ = tokio::fs::remove_file(&dest_path).await;
            return Err(EngineError::Integrity(
                "transfer ended with 0 bytes on open-ended stream".to_string(),
            ));
        }

        // Verify cryptographic checksum if specified
        if let Some(expected) = &job.expected_checksum {
            let actual =
                download_files::compute_file_checksum(&dest_path, expected.algorithm).await?;
            if !expected.matches(&actual) {
                let _ = tokio::fs::remove_file(&dest_path).await;
                return Err(EngineError::ChecksumMismatch {
                    expected: expected.expected_hex.clone(),
                    actual,
                });
            }
        }
        if staging.is_some() {
            tokio::fs::rename(&dest_path, &final_path).await?;
        }
        let dest_path = final_path;
        self.file_manager.cleanup_job_parts(&job.id).await?;

        // Commit Complete to the database first: if that fails the job is Error, and it must
        // never have been Complete in memory (Complete -> Error is not a legal transition).

        if let Some(store) = &self.store {
            let mut snap = crate::persist::JobSnapshot::from_job(job);
            snap.status = DownloadStatus::Complete;
            snap.total_bytes = Some(written);
            snap.final_path = Some(dest_path.clone());
            snap.completed_at = Some(crate::persist::iso8601_now());
            store.upsert(snap);
            store.replace_segments(job.id.clone(), chunker.segments.clone());
            store.flush().await;
            if let Some(err) = store.get_job_error(&job.id) {
                return Err(EngineError::Database(err));
            }
        }
        self.set_status(&job.id, DownloadStatus::Complete).await?;

        let mut final_evt = Self::event(job, chunker, DownloadStatus::Complete, 0, 0);
        final_evt.total_bytes = Some(written);
        final_evt.downloaded_bytes = written;
        final_evt.percent = 100.0;
        if let Some(name) = dest_path.file_name() {
            final_evt.filename = Some(name.to_string_lossy().into_owned());
        }
        final_evt.final_path = Some(dest_path.to_string_lossy().into_owned());
        let _ = progress_tx.send(final_evt).await;
        Ok(dest_path)
    }

    /// Runs workers over all unfinished segments until they finish, fail or are cancelled.
    async fn run_transfer(
        &self,
        job: &DownloadJob,
        cancel_token: &CancellationToken,
        progress_tx: &mpsc::Sender<ProgressEvent>,
    ) -> (Result<(), Failure>, DynamicChunker) {
        let max_workers = job.chunker.max_connections.max(1);
        let unfinished: Vec<usize> = job
            .chunker
            .segments
            .iter()
            .filter(|s| !s.done && s.remaining_bytes() > 0)
            .map(|s| s.index)
            .take(max_workers)
            .collect();

        let writer = match self
            .file_manager
            .open_positional_writer(&job.id, job.total_bytes)
            .await
        {
            Ok(w) => w,
            Err(e) => {
                return (
                    Err(Failure::Fatal(EngineError::Io(match e {
                        FileError::Io(io_err) => io_err,
                        _ => std::io::Error::other(e.to_string()),
                    }))),
                    job.chunker.clone(),
                );
            }
        };

        let host = crate::host_limiter::server_host_key(&job.url);
        let t = Arc::new(Transfer {
            job_id: job.id.clone(),
            url: job.url.clone(),
            host,
            validator: job.validator.clone(),
            auth: job.auth.clone(),
            ranges: job.ranges,
            http: self.http_client.clone(),
            fm: self.file_manager.clone(),
            writer,
            write_gate: RwLock::new(()),
            chunker: Mutex::new(job.chunker.clone()),
            owned: std::sync::Mutex::new(unfinished.iter().copied().collect()),
            session_bytes: AtomicU64::new(0),
            active: AtomicUsize::new(0),
            config: self.config(),
            token: cancel_token.child_token(),
            store: self.store.clone(),
            progress_tx: progress_tx.clone(),
            job_limiter: Arc::clone(&job.limiter),
            global_limiter: Arc::clone(&self.global_limiter),
            host_limiter: Arc::clone(&self.host_limiter),
        });

        let mut workers = JoinSet::new();
        for idx in unfinished {
            workers.spawn(worker(Arc::clone(&t), idx));
        }

        let stop_reporter = CancellationToken::new();
        let reporter = tokio::spawn(reporter(
            Arc::clone(&t),
            job.clone(),
            progress_tx.clone(),
            stop_reporter.clone(),
        ));

        let mut first_failure = None;
        while let Some(res) = workers.join_next().await {
            let res = res.unwrap_or_else(|e| {
                Err(Failure::Fatal(EngineError::Integrity(format!(
                    "worker panicked: {e}"
                ))))
            });
            if let Err(f) = res {
                if first_failure.is_none() {
                    t.token.cancel(); // stop sibling workers
                    first_failure = Some(f);
                }
            }
        }
        stop_reporter.cancel();
        let _ = reporter.await;
        let _ = t.writer.sync_all();

        let chunker = t.chunker.lock().await.clone();
        (first_failure.map_or(Ok(()), Err), chunker)
    }
}

/// Emits throttled `Downloading` events with a sliding-window speed.
async fn reporter(
    t: Arc<Transfer>,
    job: DownloadJob,
    tx: mpsc::Sender<ProgressEvent>,
    stop: CancellationToken,
) {
    let mut samples: VecDeque<(Instant, u64)> = VecDeque::from([(Instant::now(), 0)]);
    let mut last_segment_persist = Instant::now();
    loop {
        let snapshot = t.chunker.lock().await.clone();
        let now = Instant::now();
        let bytes = t.session_bytes.load(Ordering::Relaxed);
        samples.push_back((now, bytes));
        while samples.len() > 2 && now.duration_since(samples[0].0) > SPEED_WINDOW {
            samples.pop_front();
        }
        let (t0, b0) = samples[0];
        let elapsed = now.duration_since(t0).as_secs_f64();
        let speed = if elapsed > 0.05 {
            ((bytes - b0) as f64 / elapsed) as u64
        } else {
            0
        };
        let active = t.active.load(Ordering::Relaxed);
        let _ = tx.try_send(DownloadEngine::event(
            &job,
            &snapshot,
            DownloadStatus::Downloading,
            speed,
            active,
        ));

        if let Some(store) = &t.store {
            if now.duration_since(last_segment_persist) >= Duration::from_secs(2) {
                // Persisted progress must never lead the data on disk: snapshot only while no
                // claim is unwritten, make those bytes durable, then commit the rows.
                let durable = {
                    let _quiesced = t.write_gate.write().await;
                    t.chunker.lock().await.segments.clone()
                };
                let w = t.writer.clone();
                if let Ok(Ok(())) = tokio::task::spawn_blocking(move || w.sync_all()).await {
                    store.replace_segments(job.id.clone(), durable);
                }
                last_segment_persist = now;
            }
            if store.get_job_error(&job.id).is_some() {
                t.token.cancel();
                return;
            }
        }

        tokio::select! {
            _ = stop.cancelled() => return,
            _ = tokio::time::sleep(t.config.progress_interval) => {}
        }
    }
}

/// One connection: downloads its segment, then takes over unowned work or splits the largest
/// remaining segment (IDM-style dynamic re-segmentation) until nothing is left.
async fn worker(t: Arc<Transfer>, first: usize) -> Result<(), Failure> {
    let mut idx = first;
    loop {
        if t.token.is_cancelled() {
            return Ok(());
        }
        t.active.fetch_add(1, Ordering::Relaxed);
        let res = transfer_segment(&t, idx).await;
        t.active.fetch_sub(1, Ordering::Relaxed);
        res?;
        if t.token.is_cancelled() {
            return Ok(());
        }

        let mut c = t.chunker.lock().await;
        let mut owned = t.owned.lock().expect("owned set poisoned");
        owned.remove(&idx);
        let next_unowned = c
            .segments
            .iter()
            .find(|s| !s.done && s.remaining_bytes() > 0 && !owned.contains(&s.index))
            .map(|s| s.index);
        let next = match next_unowned {
            Some(i) => Some(i),
            None if t.ranges => c.split_largest_active_segment().map(|s| s.index),
            None => None,
        };
        match next {
            Some(i) => {
                owned.insert(i);
                idx = i;
            }
            None => return Ok(()),
        }
    }
}

/// Makes the part file and the segment's `downloaded` counter agree before (re)requesting data.
async fn reconcile_part(t: &Transfer, idx: usize) -> Result<(), EngineError> {
    if t.fm.data_part_path(&t.job_id).exists() {
        let total_on_disk = t.fm.data_part_len(&t.job_id).await?;
        let mut c = t.chunker.lock().await;
        let Some(seg) = c.segments.iter_mut().find(|s| s.index == idx) else {
            return Ok(());
        };
        if total_on_disk < seg.start + seg.downloaded {
            seg.downloaded = total_on_disk.saturating_sub(seg.start);
            seg.done = false;
        }
        return Ok(());
    }

    let on_disk = t.fm.part_len(&t.job_id, idx).await?;
    let mut c = t.chunker.lock().await;
    let Some(seg) = c.segments.iter_mut().find(|s| s.index == idx) else {
        return Ok(());
    };
    if on_disk < seg.downloaded {
        seg.downloaded = on_disk;
        seg.done = false;
    } else if on_disk > seg.downloaded {
        let keep = seg.downloaded;
        drop(c);
        t.fm.truncate_part(&t.job_id, idx, keep).await?;
    }
    Ok(())
}

/// Downloads one segment with retries. Returns `Ok` when the segment is complete or cancelled.
async fn transfer_segment(t: &Transfer, idx: usize) -> Result<(), Failure> {
    let mut attempt = 0u32;
    loop {
        if t.token.is_cancelled() {
            return Ok(());
        }
        reconcile_part(t, idx).await.map_err(Failure::Fatal)?;

        let (offset, end, open_ended) = {
            let mut c = t.chunker.lock().await;
            let Some(seg) = c.segment(idx).cloned() else {
                return Ok(());
            };
            if seg.done || (!seg.is_open_ended() && seg.remaining_bytes() == 0) {
                c.mark_segment_done(idx);
                return Ok(());
            }
            if !t.ranges && seg.downloaded > 0 {
                // No range support: a broken connection can only be recovered from byte 0.
                c.reset_segment(idx);
                drop(c);
                if t.fm.data_part_path(&t.job_id).exists() {
                    // A preallocated file is simply overwritten from 0. A file of unknown length
                    // must be truncated, or a shorter second response leaves a stale tail.
                    if seg.is_open_ended() {
                        t.writer
                            .set_len(0)
                            .map_err(|e| Failure::Fatal(EngineError::File(e)))?;
                    }
                } else {
                    t.fm.truncate_part(&t.job_id, idx, 0)
                        .await
                        .map_err(|e| Failure::Fatal(e.into()))?;
                }
                (seg.start, seg.end, seg.is_open_ended())
            } else {
                (seg.current_offset(), seg.end, seg.is_open_ended())
            }
        };

        let end_opt = if open_ended {
            None
        } else {
            match request_cap(&t.config, &t.url) {
                Some(cap) if t.ranges => Some(end.min(offset.saturating_add(cap - 1))),
                _ => Some(end),
            }
        };
        let capped = end_opt.is_some_and(|e| e < end);
        let _host_permit = tokio::select! {
            _ = t.token.cancelled() => return Ok(()),
            permit = t.host_limiter.acquire(&t.host) => permit,
        };
        let err = match t
            .http
            .fetch_range_with_auth(
                &t.url,
                offset,
                end_opt,
                t.validator.as_deref(),
                t.auth.as_ref(),
            )
            .await
        {
            Ok(resp) => match stream_body(t, idx, resp, capped)
                .await
                .map_err(Failure::Fatal)?
            {
                StreamEnd::Complete | StreamEnd::Cancelled => return Ok(()),
                StreamEnd::ChunkDone => {
                    attempt = 0;
                    continue;
                }
                StreamEnd::Interrupted { progressed, err } => {
                    if progressed {
                        attempt = 0; // forward progress: the connection is usable, keep going
                    }
                    err
                }
            },
            Err(e @ (HttpError::RangeIgnored { .. } | HttpError::RemoteChanged)) => {
                return Err(Failure::Restart(e))
            }
            Err(e) => e,
        };
        drop(_host_permit);

        if !err.is_transient() {
            return Err(Failure::Fatal(EngineError::Http(err)));
        }
        attempt += 1;
        let Some(delay) = t.config.retry.delay(attempt, err.retry_after()) else {
            return Err(Failure::Fatal(EngineError::RetriesExhausted {
                attempts: attempt - 1,
                code: err.code(),
                message: err.to_string(),
            }));
        };
        tracing::warn!(
            "[DownloadForge Engine] job {} segment {} retry {} in {:?}: {}",
            t.job_id,
            idx,
            attempt,
            delay,
            err
        );
        let chunker_snap = {
            let ch = t.chunker.lock().await;
            ch.clone()
        };
        let downloaded = chunker_snap.total_downloaded();
        let total = chunker_snap.total_bytes;
        let percent = match total {
            Some(0) => 100.0,
            Some(tot) if tot > 0 => downloaded as f64 / tot as f64 * 100.0,
            _ => 0.0,
        };
        // `try_send`: a slow consumer must not stall a worker (Phase 2 review note). The
        // terminal Error/Complete events are still sent with an awaited `send`.
        let _ = t.progress_tx.try_send(ProgressEvent {
            job_id: t.job_id.clone(),
            total_bytes: total,
            downloaded_bytes: downloaded,
            speed_bytes_per_sec: 0,
            percent,
            status: DownloadStatus::RetryWait,
            active_connections: t.active.load(Ordering::Relaxed),
            segments: chunker_snap.segments.clone(),
            error_code: Some(err.code()),
            error_message: Some(err.to_string()),
            filename: None,
            final_path: None,
        });
        tokio::select! {
            _ = t.token.cancelled() => return Ok(()),
            _ = tokio::time::sleep(delay) => {}
        }
    }
}

/// Streams a validated response into the segment's part file, writing only claimed bytes.
async fn stream_body(
    t: &Transfer,
    idx: usize,
    resp: reqwest::Response,
    capped: bool,
) -> Result<StreamEnd, EngineError> {
    let mut stream = resp.bytes_stream();
    let mut progressed = false;
    loop {
        let next = tokio::select! {
            biased;
            _ = t.token.cancelled() => {
                let _ = t.writer.sync_all();
                return Ok(StreamEnd::Cancelled);
            }
            r = tokio::time::timeout(t.config.idle_timeout, stream.next()) => r,
        };
        let chunk = match next {
            Err(_) => {
                let _ = t.writer.sync_all();
                return Ok(StreamEnd::Interrupted {
                    progressed,
                    err: HttpError::Stalled(t.config.idle_timeout),
                });
            }
            Ok(Some(Err(e))) => {
                let _ = t.writer.sync_all();
                return Ok(StreamEnd::Interrupted {
                    progressed,
                    err: HttpClient::net_error(e),
                });
            }
            Ok(None) => {
                let _ = t.writer.sync_all();
                let mut c = t.chunker.lock().await;
                let Some(seg) = c.segment(idx).cloned() else {
                    return Ok(StreamEnd::Complete);
                };
                if seg.is_open_ended() {
                    if seg.downloaded == 0 {
                        return Ok(StreamEnd::Interrupted {
                            progressed,
                            err: HttpError::UnexpectedEof,
                        });
                    }
                    c.mark_segment_done(idx);
                    return Ok(StreamEnd::Complete);
                }
                if seg.done || seg.remaining_bytes() == 0 {
                    return Ok(StreamEnd::Complete);
                }
                if capped && progressed {
                    return Ok(StreamEnd::ChunkDone);
                }
                return Ok(StreamEnd::Interrupted {
                    progressed,
                    err: HttpError::UnexpectedEof,
                });
            }
            Ok(Some(Ok(chunk))) => chunk,
        };

        // Contract A5.10: Rate limiter wait happens before claim and before acquiring write_gate
        t.job_limiter.acquire(chunk.len(), Some(&t.token)).await;
        t.global_limiter.acquire(chunk.len(), Some(&t.token)).await;

        if t.token.is_cancelled() {
            let _ = t.writer.sync_all();
            return Ok(StreamEnd::Cancelled);
        }

        // Claim under the lock; the segment's end may have moved since the request was sent.
        // The gate stays held until the claimed bytes are written (see `Transfer::write_gate`).
        let gate = t.write_gate.read().await;
        let (take, seg_done, write_offset) = {
            let mut c = t.chunker.lock().await;
            let Some(seg) = c.segment(idx) else {
                return Ok(StreamEnd::Complete);
            };
            let write_offset = seg.start + seg.downloaded;
            let take = c.claim(idx, chunk.len() as u64);
            (
                take,
                c.segment(idx).map(|s| s.done).unwrap_or(true),
                write_offset,
            )
        };
        if take > 0 {
            if let Err(e) = t.writer.write_at(write_offset, &chunk[..take as usize]) {
                t.chunker.lock().await.unclaim(idx, take);
                return Err(EngineError::Io(match e {
                    FileError::Io(io_err) => io_err,
                    _ => std::io::Error::other(e.to_string()),
                }));
            }
            t.session_bytes.fetch_add(take, Ordering::Relaxed);
            progressed = true;
        }
        drop(gate);
        if seg_done || take < chunk.len() as u64 {
            let _ = t.writer.sync_all();
            return Ok(StreamEnd::Complete);
        }
    }
}
