//! DownloadForge FFI: Stable C-ABI interface for native C++/Qt desktop integration.
//!
//! Threading contract (see `include/downloadforge.h`):
//! - Every `df_download_*` call returns immediately; network work runs on the engine's runtime.
//! - Progress is delivered through the registered callback **on an engine thread**. Pointers inside
//!   `DfProgressData` (job id, segments, error strings) are valid only for the duration of the call.
//! - Job lifecycle: `add` (status PROBING, background probe) → `start` (may be called before the
//!   probe finishes; the job starts when ready) → DOWNLOADING → COMPLETE | ERROR | PAUSED | CANCELLED.

use download_core::engine::{DownloadEngine, ProgressEvent};
use download_core::muxer::{extract_audio_to_mp3, mux_video_and_audio};
use download_core::persist::{extract_safe_headers_and_public_only, iso8601_now};
use download_core::scheduler::{PowerAction, QueueScheduler};
use download_core::segment::Segment;
use download_core::state::DownloadStatus;
use download_core::EngineError;
use download_http::{is_blocked_forward_header, HttpClient, RequestAuth};
use download_storage::{DownloadKind, DownloadRecord, SegmentRecord, SiteCredential, Storage};
use std::collections::HashMap;
use std::ffi::{CStr, CString};
use std::ops::Deref;
use std::os::raw::{c_char, c_double, c_int, c_void};
use std::panic::catch_unwind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use tokio::runtime::Runtime;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

// --- Error Codes ---
pub const DF_OK: c_int = 0;
pub const DF_ERR_NULL_PTR: c_int = -1;
pub const DF_ERR_INVALID_UTF8: c_int = -2;
pub const DF_ERR_ENGINE: c_int = -3;
pub const DF_ERR_NOT_FOUND: c_int = -4;
pub const DF_ERR_PANIC: c_int = -5;
pub const DF_ERR_ALREADY_RUNNING: c_int = -6;

/// Recovers from poisoned mutexes without panicking across FFI boundaries.
#[inline]
pub(crate) fn safe_lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    match m.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

/// Catches any unexpected panics and prevents unwinding into C callers.
macro_rules! ffi_guard {
    ($default:expr, $body:expr) => {
        match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| $body)) {
            Ok(res) => res,
            Err(_) => {
                tracing::error!("panic caught across FFI boundary");
                $default
            }
        }
    };
}

/// Incremented whenever a struct layout or function contract in `downloadforge.h` changes.
pub const DF_ABI_VERSION: u32 = 13;

// --- Status codes (must match df_download_status_t) ---
pub const DF_STATUS_QUEUED: c_int = 0;
pub const DF_STATUS_PROBING: c_int = 1;
pub const DF_STATUS_DOWNLOADING: c_int = 2;
pub const DF_STATUS_PAUSED: c_int = 3;
pub const DF_STATUS_ASSEMBLING: c_int = 4;
pub const DF_STATUS_COMPLETE: c_int = 5;
pub const DF_STATUS_ERROR: c_int = 6;
pub const DF_STATUS_CANCELLED: c_int = 7;
pub const DF_STATUS_RETRY_WAIT: c_int = 8;
pub const DF_STATUS_VERIFYING: c_int = 9;
pub const DF_STATUS_CREATED: c_int = 10;
pub const DF_STATUS_REMOVED: c_int = 11;

/// The single mapping from engine states to C status codes.
pub fn status_code(s: DownloadStatus) -> c_int {
    match s {
        DownloadStatus::Created => DF_STATUS_CREATED,
        DownloadStatus::Queued => DF_STATUS_QUEUED,
        DownloadStatus::Probing => DF_STATUS_PROBING,
        DownloadStatus::Downloading => DF_STATUS_DOWNLOADING,
        DownloadStatus::RetryWait => DF_STATUS_RETRY_WAIT,
        DownloadStatus::Assembling => DF_STATUS_ASSEMBLING,
        DownloadStatus::Verifying => DF_STATUS_VERIFYING,
        DownloadStatus::Complete => DF_STATUS_COMPLETE,
        DownloadStatus::Paused => DF_STATUS_PAUSED,
        DownloadStatus::Cancelled => DF_STATUS_CANCELLED,
        DownloadStatus::Error => DF_STATUS_ERROR,
        DownloadStatus::Removed => DF_STATUS_REMOVED,
    }
}

// --- C-ABI Data Structures ---

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct DfSegmentInfo {
    pub index: u32,
    pub start: u64,
    pub end: u64,
    pub downloaded: u64,
    pub done: c_int, // 1 for true, 0 for false
}

#[repr(C)]
pub struct DfProgressData {
    pub job_id: *const c_char,
    pub total_bytes: u64,
    pub downloaded_bytes: u64,
    pub speed_bytes_per_sec: u64,
    pub percent: c_double,
    pub status: c_int,
    pub active_connections: u32,
    pub segment_count: u32,
    pub segments: *const DfSegmentInfo,
    /// Stable machine-readable error code (e.g. "HTTP_404", "NET_TIMEOUT"); NULL unless status is ERROR.
    pub error_code: *const c_char,
    /// Human-readable error description; NULL unless status is ERROR.
    pub error_message: *const c_char,
    /// The engine's current name for the file (ABI v6); NULL when the event carries none.
    pub filename: *const c_char,
    /// Absolute path of the finished file; set only on COMPLETE (ABI v6).
    pub final_path: *const c_char,
}

pub type DfProgressCallback =
    unsafe extern "C" fn(data: *const DfProgressData, user_data: *mut c_void);

pub type DfSettingsChangeCallback =
    unsafe extern "C" fn(key: *const c_char, value: *const c_char, user_data: *mut c_void);

pub type DfQueueFinishedCallback =
    unsafe extern "C" fn(queue_name: *const c_char, power_action: c_int, user_data: *mut c_void);

#[repr(C)]
pub struct DfQueueInfo {
    pub name: *mut c_char,
    pub schedule_type: c_int,
    pub start_time_secs: u64,
    pub stop_time_secs: u32,
    pub days_mask: u32,
    pub max_simultaneous: u32,
    pub retry_count: u32,
    pub power_action: c_int,
    pub is_running: c_int,
    pub queued_count: u32,
    pub active_count: u32,
    pub completed_count: u32,
}

#[repr(C)]
pub struct DfProbeResult {
    pub success: c_int,
    pub total_bytes: u64,
    pub ranges_supported: c_int,
    pub validator: *mut c_char,
    pub error_message: *mut c_char,
}

#[repr(C)]
pub struct DfJobInfo {
    pub id: *const c_char,
    pub url: *const c_char,
    pub filename: *const c_char,
    pub directory: *const c_char,
    pub final_path: *const c_char,
    pub total_bytes: u64,
    pub downloaded_bytes: u64,
    pub status: c_int,
    pub error_code: *const c_char,
    pub error_message: *const c_char,
    pub category: *const c_char,
}

// --- Engine Context ---

/// How a cancellation should be reported: PAUSED (3) or CANCELLED/stopped (7).
struct ActiveJob {
    cancel_token: CancellationToken,
    stop_mode: AtomicU8,
    /// Set when `start` is called while the previous run is still winding down.
    resume_requested: AtomicBool,
}

#[derive(Clone)]
struct PlainSpec {
    url: String,
    filename: String,
    dir: PathBuf,
    connections: usize,
    auth: Option<RequestAuth>,
}

// Few entries live at a time; boxing the adaptive variant would only add indirection.
#[allow(clippy::large_enum_variant)]
#[derive(Clone)]
enum JobKind {
    Plain(PlainSpec),
    Adaptive {
        video: PlainSpec,
        audio: PlainSpec,
        video_job_id: String,
        audio_job_id: String,
        output_dir: PathBuf,
        output_name: String,
    },
    Sabr(Option<Arc<download_sabr::SabrDownloader>>),
    Hls(Option<Arc<download_hls::HlsDownloader>>),
    Dash(Option<Arc<download_dash::DashDownloader>>),
    /// FTP/FTPS (P7-3). The job and its `public_only` policy; the downloader is built per run
    /// with the current Site Manager login and file-exists policy.
    Ftp(download_ftp::FtpJob, bool),
    /// A page to resolve with yt-dlp (P7-6); becomes `Plain` or `Adaptive` once resolved.
    Resolve(ResolveSpec),
    /// BitTorrent (P7-10, `torrent` feature): a magnet link or a local .torrent file.
    #[cfg_attr(not(feature = "torrent"), allow(dead_code))]
    Torrent {
        source: String,
        dir: PathBuf,
    },
}

/// What a resolver job needs until yt-dlp has turned its page into media URLs.
#[derive(Clone)]
struct ResolveSpec {
    dir: PathBuf,
    /// Requested file name; empty means the title yt-dlp reports.
    filename: String,
    connections: usize,
    public_only: bool,
    /// Browser headers (Referer, User-Agent...), already filtered.
    headers: HashMap<String, String>,
    /// yt-dlp format selector; None = best video + best audio.
    format: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Preparing,
    Ready,
    Failed,
}

struct JobEntry {
    kind: JobKind,
    phase: Phase,
    start_when_ready: bool,
    /// Per-job overrides the UI may set before the engine job exists; applied right before
    /// every run (`apply_job_overrides`). Held in memory only; persisting them is Phase 5.
    speed_limit: Option<u64>,
    file_exists_policy: Option<download_files::FileExistsPolicy>,
}

/// Engine state shared with background tasks.
struct Shared {
    engine: DownloadEngine,
    http_client: HttpClient,
    scheduler: QueueScheduler,
    storage: Arc<Mutex<Storage>>,
    storage_error: Mutex<Option<String>>,
    /// The engine's data directory for partial files (HLS/DASH/FTP state lives here, not in /tmp,
    /// so it survives a reboot).
    parts_dir: PathBuf,
    /// Site Manager and proxy passwords (P7-5): the OS keyring, never SQLite.
    secrets: Arc<dyn download_storage::secrets::SecretStore>,
    cached_proxy_password: Mutex<Option<String>>,
    cached_has_proxy_password: std::sync::atomic::AtomicI32,
    /// Orders proxy-password keyring writes (last call wins).
    proxy_pw_gen: std::sync::atomic::AtomicU64,
    proxy_pw_write: Mutex<()>,
    /// The BitTorrent session (P7-10), created on first use.
    #[cfg(feature = "torrent")]
    torrent: tokio::sync::OnceCell<Arc<librqbit::Session>>,
    /// Conversions to run when a job completes (P7-7); its Complete event waits for them.
    conversions: Mutex<HashMap<String, (download_core::convert::ConvertTarget, Option<String>)>>,
    /// Lock order: `active_jobs` before `jobs`.
    active_jobs: Mutex<HashMap<String, Arc<ActiveJob>>>,
    jobs: Mutex<HashMap<String, JobEntry>>,
    callback: Mutex<Option<(DfProgressCallback, usize)>>, // function pointer and user_data as usize
    settings_callback: Mutex<Option<(DfSettingsChangeCallback, usize)>>,
    queue_finished_callback: Mutex<Option<(DfQueueFinishedCallback, usize)>>,
    mock_power: Arc<download_core::power::MockPowerExecutor>,
    use_mock_power: std::sync::atomic::AtomicBool,
}

struct EngineContext {
    runtime: Runtime,
    shared: Arc<Shared>,
}

impl Deref for EngineContext {
    type Target = Shared;
    fn deref(&self) -> &Shared {
        &self.shared
    }
}

// Opaque handle for C/C++
pub type DfEngineHandle = *mut c_void;

// --- Progress emission ---

#[derive(Clone, Default)]
struct Snapshot {
    total: u64,
    downloaded: u64,
    percent: f64,
    segments: Vec<Segment>,
    filename: Option<String>,
    final_path: Option<String>,
}

impl Snapshot {
    fn of(e: &ProgressEvent) -> Self {
        Snapshot {
            total: e.total_bytes.unwrap_or(0),
            downloaded: e.downloaded_bytes,
            percent: e.percent,
            segments: e.segments.clone(),
            filename: e.filename.clone(),
            final_path: e.final_path.clone(),
        }
    }
}

struct Report<'a> {
    snap: &'a Snapshot,
    speed: u64,
    status: c_int,
    active: u32,
    error: Option<(&'a str, &'a str)>,
}

/// The one place that builds a `DfProgressData` and invokes the C callback.
fn emit(shared: &Shared, job_id: &str, r: &Report) {
    // A job with a pending conversion is complete only once its file is converted (P7-7).
    if r.status == DF_STATUS_COMPLETE
        && shared
            .conversions
            .lock()
            .is_ok_and(|m| m.contains_key(job_id))
    {
        return;
    }
    let Some((cb, user_data)) = shared.callback.lock().ok().and_then(|g| *g) else {
        return;
    };
    let c_jid = CString::new(job_id).unwrap_or_default();
    let segs: Vec<DfSegmentInfo> = r
        .snap
        .segments
        .iter()
        .map(|s| DfSegmentInfo {
            index: s.index as u32,
            start: s.start,
            end: s.end,
            downloaded: s.downloaded,
            done: s.done as c_int,
        })
        .collect();
    let (code, msg) = match r.error {
        Some((c, m)) => (
            CString::new(c).ok(),
            CString::new(m.replace('\0', " ")).ok(),
        ),
        None => (None, None),
    };
    let c_fname = r
        .snap
        .filename
        .as_deref()
        .and_then(|f| CString::new(f).ok());
    let c_final = r
        .snap
        .final_path
        .as_deref()
        .and_then(|f| CString::new(f).ok());
    let data = DfProgressData {
        job_id: c_jid.as_ptr(),
        total_bytes: r.snap.total,
        downloaded_bytes: r.snap.downloaded,
        speed_bytes_per_sec: r.speed,
        percent: r.snap.percent,
        status: r.status,
        active_connections: r.active,
        segment_count: segs.len() as u32,
        segments: if segs.is_empty() {
            std::ptr::null()
        } else {
            segs.as_ptr()
        },
        error_code: code.as_ref().map_or(std::ptr::null(), |c| c.as_ptr()),
        error_message: msg.as_ref().map_or(std::ptr::null(), |c| c.as_ptr()),
        filename: c_fname.as_ref().map_or(std::ptr::null(), |f| f.as_ptr()),
        final_path: c_final.as_ref().map_or(std::ptr::null(), |f| f.as_ptr()),
    };
    // SAFETY: the callback contract is documented in downloadforge.h; all pointers outlive the call.
    unsafe { cb(&data, user_data as *mut c_void) };
}

fn emit_status(
    shared: &Shared,
    job_id: &str,
    snap: &Snapshot,
    status: c_int,
    error: Option<(&str, &str)>,
) {
    emit(
        shared,
        job_id,
        &Report {
            snap,
            speed: 0,
            status,
            active: 0,
            error,
        },
    );
}

fn emit_event(shared: &Shared, job_id: &str, e: &ProgressEvent) {
    let snap = Snapshot::of(e);
    let err = match (e.error_code.as_deref(), e.error_message.as_deref()) {
        (Some(c), Some(m)) => Some((c, m)),
        (Some(c), None) => Some((c, "")),
        (None, Some(m)) => Some(("", m)),
        (None, None) => None,
    };
    emit(
        shared,
        job_id,
        &Report {
            snap: &snap,
            speed: e.speed_bytes_per_sec,
            status: status_code(e.status),
            active: e.active_connections as u32,
            error: err,
        },
    );
}

/// Terminal states are reported by the FFI itself (with mode and error details), not forwarded.
fn is_terminal(s: DownloadStatus) -> bool {
    matches!(
        s,
        DownloadStatus::Paused | DownloadStatus::Error | DownloadStatus::Cancelled
    )
}

/// Forwards non-terminal engine events and returns the last snapshot seen.
fn spawn_forwarder(
    shared: Arc<Shared>,
    job_id: String,
    mut rx: mpsc::Receiver<ProgressEvent>,
) -> tokio::task::JoinHandle<Snapshot> {
    tokio::spawn(async move {
        let mut last = Snapshot::default();
        while let Some(e) = rx.recv().await {
            if !is_terminal(e.status) {
                emit_event(&shared, &job_id, &e);
            }
            last = Snapshot::of(&e);
        }
        last
    })
}

// --- Job orchestration ---

enum Outcome {
    Done,
    Cancelled,
    Failed(String, String),
    /// The job was turned into another kind (YouTube SABR → yt-dlp) and must be prepared and
    /// run again.
    Requeued,
}

fn engine_failure(e: &EngineError) -> Outcome {
    match e {
        EngineError::Cancelled => Outcome::Cancelled,
        _ => Outcome::Failed(e.code(), e.to_string()),
    }
}

fn spec_job_with_parent(
    engine: &DownloadEngine,
    id: &str,
    parent_id: Option<String>,
    s: &PlainSpec,
) -> impl std::future::Future<Output = Result<(), EngineError>> {
    let (engine, id, parent_id, s) = (engine.clone(), id.to_string(), parent_id, s.clone());
    async move {
        engine
            .prepare_job_with_parent_auth(
                &id,
                parent_id,
                &s.url,
                &s.filename,
                s.dir,
                s.connections,
                s.auth,
            )
            .await
            .map(|_| ())
    }
}

fn spec_job(
    engine: &DownloadEngine,
    id: &str,
    s: &PlainSpec,
) -> impl std::future::Future<Output = Result<(), EngineError>> {
    spec_job_with_parent(engine, id, None, s)
}

/// Probes in the background, then starts the job if `start` was requested meanwhile.
fn spawn_prepare(shared: Arc<Shared>, rt: &tokio::runtime::Handle, job_id: String) {
    let rt2 = rt.clone();
    rt.spawn(async move {
        let kind = match shared
            .jobs
            .lock()
            .ok()
            .and_then(|m| m.get(&job_id).map(|e| e.kind.clone()))
        {
            Some(k) => k,
            None => return,
        };
        emit_status(
            &shared,
            &job_id,
            &Snapshot::default(),
            DF_STATUS_PROBING,
            None,
        );
        // P7-6 / P7-9: resolver jobs ask yt-dlp for media URLs first (again on a retry, so
        // expired URLs are replaced while the downloaded bytes are kept).
        let (kind, already_prepared) = match resolve_step(&shared, &job_id, kind).await {
            Ok(v) => v,
            Err((code, msg)) => {
                fail_prepare(&shared, &job_id, &code, &msg);
                return;
            }
        };
        let res = if already_prepared {
            Ok(())
        } else {
            match &kind {
                JobKind::Plain(s) => spec_job(&shared.engine, &job_id, s).await,
                JobKind::Adaptive {
                    video,
                    audio,
                    video_job_id,
                    audio_job_id,
                    ..
                } => {
                    let (v, a) = tokio::join!(
                        spec_job_with_parent(
                            &shared.engine,
                            video_job_id,
                            Some(job_id.clone()),
                            video
                        ),
                        spec_job_with_parent(
                            &shared.engine,
                            audio_job_id,
                            Some(job_id.clone()),
                            audio
                        )
                    );
                    v.and(a)
                }
                JobKind::Sabr(_) => Ok(()),
                JobKind::Hls(_) => Ok(()),
                JobKind::Dash(_) => Ok(()),
                JobKind::Ftp(..) => Ok(()),
                JobKind::Resolve(_) => Ok(()),
                JobKind::Torrent { .. } => Ok(()),
            }
        };
        // The engine writes its record through the async store; make sure it exists before the
        // user's overrides and queue membership (set while probing) are attached to it.
        if let Some(store) = shared.engine.store() {
            store.flush().await;
        }
        let start = {
            let mut jobs = safe_lock(&shared.jobs);
            let Some(entry) = jobs.get_mut(&job_id) else {
                return;
            };
            entry.phase = if res.is_ok() {
                Phase::Ready
            } else {
                Phase::Failed
            };
            std::mem::take(&mut entry.start_when_ready)
        };
        let still_listed = shared
            .jobs
            .lock()
            .map(|j| j.contains_key(&job_id))
            .unwrap_or(false);
        if let Ok(storage) = shared.storage.lock() {
            let existing = match storage.get_download(&job_id) {
                Ok(Some(record)) => Some(record),
                // Only a failed probe needs a record made here (P9-0), and only for a job that
                // has not been deleted meanwhile.
                _ if res.is_err() && still_listed => fallback_record(Some(&kind), &job_id),
                _ => None,
            };
            if let Some(mut r) = existing {
                if res.is_ok() {
                    r.status = if start {
                        "downloading".to_string()
                    } else {
                        "queued".to_string()
                    };
                } else {
                    r.status = "error".to_string();
                    if let Err(ref err) = res {
                        r.error_code = Some(err.code().to_string());
                        r.error_message = Some(err.to_string());
                    } else {
                        r.error_code = Some("PROBE_FAILED".to_string());
                    }
                }
                r.updated_at = iso8601_now();
                let _ = storage.upsert_download(&r);
            }
        }
        if res.is_ok() {
            persist_job_overrides(&shared, &job_id);
        }
        match res {
            Ok(()) if start => {
                emit_status(
                    &shared,
                    &job_id,
                    &Snapshot::default(),
                    DF_STATUS_QUEUED,
                    None,
                );
                spawn_run(shared, &rt2, job_id);
            }
            Ok(()) => emit_status(
                &shared,
                &job_id,
                &Snapshot::default(),
                DF_STATUS_QUEUED,
                None,
            ),
            Err(e) => {
                tracing::warn!("[DownloadForge FFI] probe failed for job {}: {}", job_id, e);
                emit_status(
                    &shared,
                    &job_id,
                    &Snapshot::default(),
                    DF_STATUS_ERROR,
                    Some((&e.code(), &e.to_string())),
                );
            }
        }
    });
}

/// `magnet:?...`, or a local `.torrent` file (not an http URL: that is a normal download).
fn is_torrent_source(s: &str) -> bool {
    let t = s.trim();
    t.starts_with("magnet:?")
        || (!t.contains("://") && t.to_ascii_lowercase().ends_with(".torrent"))
}

fn add_torrent(ctx: &EngineContext, source: &str, dir: &str) -> Result<String, c_int> {
    if !is_torrent_source(source) {
        return Err(DF_ERR_ENGINE);
    }
    if !source.starts_with("magnet:") && !Path::new(source).is_file() {
        return Err(DF_ERR_NOT_FOUND);
    }
    let job_id = Uuid::new_v4().to_string();
    let rec = download_storage::DownloadRecord {
        id: job_id.clone(),
        kind: download_storage::DownloadKind::Plain,
        parent_id: None,
        url: source.to_string(),
        filename: String::new(),
        directory: dir.to_string(),
        category: String::new(),
        connections: 1,
        total_bytes: None,
        status: "queued".to_string(),
        validator: None,
        ranges: true,
        safe_headers_json: String::new(),
        public_only: false,
        error_code: None,
        error_message: None,
        final_path: None,
        created_at: iso8601_now(),
        updated_at: iso8601_now(),
        completed_at: None,
        speed_limit: 0,
        file_exists_policy: None,
        queue_name: None,
    };
    if let Ok(st) = ctx.storage.lock() {
        st.upsert_download(&rec).map_err(|_| DF_ERR_ENGINE)?;
    }
    register(
        ctx,
        &job_id,
        JobKind::Torrent {
            source: source.to_string(),
            dir: PathBuf::from(dir),
        },
        Phase::Ready,
    );
    Ok(job_id)
}

/// The shared torrent session: no listening port (outgoing connections only), no UPnP, no
/// local service discovery, no DHT state on disk; DHT itself follows `torrent.dht`.
#[cfg(feature = "torrent")]
async fn torrent_session(shared: &Arc<Shared>) -> Result<Arc<librqbit::Session>, String> {
    let dht = shared
        .storage
        .lock()
        .ok()
        .and_then(|s| s.get_typed_settings().ok())
        .is_none_or(|t| t.torrent_dht);
    let parts = shared.parts_dir.join("torrents");
    shared
        .torrent
        .get_or_try_init(|| async move {
            let opts = librqbit::SessionOptions {
                dht: dht.then(|| librqbit::DhtSessionConfig {
                    persistence: None,
                    ..Default::default()
                }),
                listen: None,
                persistence: None,
                disable_local_service_discovery: true,
                ..Default::default()
            };
            librqbit::Session::new_with_opts(parts, opts)
                .await
                .map_err(|e| e.to_string())
        })
        .await
        .cloned()
}

#[cfg(feature = "torrent")]
async fn run_torrent(
    shared: &Arc<Shared>,
    job_id: &str,
    source: &str,
    dir: &Path,
    token: CancellationToken,
) -> (Outcome, Snapshot) {
    let failed = |m: String| {
        (
            Outcome::Failed("TORRENT_FAILED".into(), m),
            Snapshot::default(),
        )
    };
    let session = match torrent_session(shared).await {
        Ok(s) => s,
        Err(e) => return failed(e),
    };
    let add = if source.starts_with("magnet:") {
        librqbit::AddTorrent::Url(source.to_string().into())
    } else {
        match std::fs::read(source) {
            Ok(b) => librqbit::AddTorrent::TorrentFileBytes(b.into()),
            Err(e) => return failed(format!("cannot read {source}: {e}")),
        }
    };
    let opts = librqbit::AddTorrentOptions {
        output_folder: Some(dir.to_string_lossy().into_owned()),
        // Existing files are checked piece by piece and kept (resume after a restart).
        overwrite: true,
        ..Default::default()
    };
    set_record_status(shared, job_id, "downloading", None);
    let handle = tokio::select! {
        _ = token.cancelled() => return (Outcome::Cancelled, Snapshot::default()),
        r = session.add_torrent(add, Some(opts)) => match r {
            Ok(librqbit::AddTorrentResponse::Added(_, h))
            | Ok(librqbit::AddTorrentResponse::AlreadyManaged(_, h)) => h,
            Ok(_) => return failed("the torrent has no files to download".into()),
            Err(e) => return failed(e.to_string()),
        },
    };
    if handle.is_paused() {
        if let Err(e) = session.unpause(&handle).await {
            return failed(e.to_string());
        }
    }
    let snap = |h: &Arc<librqbit::ManagedTorrent>| {
        let st = h.stats();
        Snapshot {
            total: st.total_bytes,
            downloaded: st.progress_bytes,
            percent: if st.total_bytes > 0 {
                (st.progress_bytes as f64 * 100.0 / st.total_bytes as f64).min(99.9)
            } else {
                0.0
            },
            segments: Vec::new(),
            filename: h.name(),
            final_path: None,
        }
    };
    let done = handle.wait_until_completed();
    tokio::pin!(done);
    loop {
        tokio::select! {
            _ = token.cancelled() => {
                let _ = session.pause(&handle).await;
                return (Outcome::Cancelled, snap(&handle));
            }
            r = &mut done => {
                if let Err(e) = r {
                    return failed(e.to_string());
                }
                break;
            }
            _ = tokio::time::sleep(std::time::Duration::from_millis(500)) => {
                emit_status(shared, job_id, &snap(&handle), DF_STATUS_DOWNLOADING, None);
            }
        }
    }
    let name = handle.name().unwrap_or_default();
    // Where librqbit really wrote it: a torrent added twice keeps its first folder.
    let path = handle.output_folder().join(&name);
    let total = handle.stats().total_bytes;
    if let Ok(st) = shared.storage.lock() {
        if let Ok(Some(mut r)) = st.get_download(job_id) {
            r.status = "complete".to_string();
            r.filename = name.clone();
            r.final_path = Some(path.to_string_lossy().into_owned());
            r.total_bytes = Some(total);
            r.completed_at = Some(iso8601_now());
            r.updated_at = iso8601_now();
            let _ = st.upsert_download(&r);
        }
    }
    // Stop sharing once complete: DownloadForge downloads, it does not seed.
    let _ = session.pause(&handle).await;
    let last = Snapshot {
        total,
        downloaded: total,
        percent: 100.0,
        segments: Vec::new(),
        filename: Some(name),
        final_path: Some(path.to_string_lossy().into_owned()),
    };
    emit_status(shared, job_id, &last, DF_STATUS_COMPLETE, None);
    (Outcome::Done, last)
}

fn load_conversions(
    storage: &Arc<Mutex<Storage>>,
) -> HashMap<String, (download_core::convert::ConvertTarget, Option<String>)> {
    let Ok(st) = storage.lock() else {
        return HashMap::new();
    };
    st.conversions()
        .unwrap_or_default()
        .into_iter()
        .filter(|(id, ..)| {
            st.get_download(id)
                .ok()
                .flatten()
                .is_some_and(|r| r.status != "complete")
        })
        .filter_map(|(id, f, kbps, title)| {
            download_core::convert::ConvertTarget::parse(&f, kbps).map(|t| (id, (t, title)))
        })
        .collect()
}

/// Converts a completed job's file when a conversion was requested (P7-7), then reports the
/// completion with the converted file. On failure the downloaded file is kept and the job is
/// reported as CONVERT_FAILED.
async fn finish_conversion(shared: &Arc<Shared>, job_id: &str) {
    let pending = shared
        .conversions
        .lock()
        .ok()
        .and_then(|m| m.get(job_id).cloned());
    let Some((target, title)) = pending else {
        return;
    };
    let path = shared
        .storage
        .lock()
        .ok()
        .and_then(|s| s.get_download(job_id).ok().flatten())
        .and_then(|r| r.final_path);
    emit_status(
        shared,
        job_id,
        &Snapshot::default(),
        DF_STATUS_ASSEMBLING,
        None,
    );
    let result = match path {
        Some(p) => {
            let input = PathBuf::from(p);
            let t = target.clone();
            tokio::task::spawn_blocking(move || {
                download_core::convert::convert(&input, &t, title.as_deref())
            })
            .await
            .map_err(|e| e.to_string())
            .and_then(|r| r.map_err(|e| e.to_string()))
        }
        None => Err("the download finished without a file to convert".into()),
    };
    if let Ok(mut m) = shared.conversions.lock() {
        m.remove(job_id);
    }
    if let Ok(st) = shared.storage.lock() {
        let _ = st.set_conversion(job_id, None);
    }
    match result {
        Ok(out) => {
            let size = std::fs::metadata(&out).map(|m| m.len()).unwrap_or(0);
            let name = out.file_name().map(|n| n.to_string_lossy().into_owned());
            if let Ok(st) = shared.storage.lock() {
                if let Ok(Some(mut r)) = st.get_download(job_id) {
                    r.final_path = Some(out.to_string_lossy().into_owned());
                    if let Some(n) = &name {
                        r.filename = n.clone();
                    }
                    r.total_bytes = Some(size);
                    r.updated_at = iso8601_now();
                    let _ = st.upsert_download(&r);
                }
            }
            let done = Snapshot {
                total: size,
                downloaded: size,
                percent: 100.0,
                segments: Vec::new(),
                filename: name,
                final_path: Some(out.to_string_lossy().into_owned()),
            };
            emit_status(shared, job_id, &done, DF_STATUS_COMPLETE, None);
        }
        Err(msg) => {
            let msg = format!(
                "Downloaded, but the conversion to {} failed: {msg}",
                target.extension()
            );
            set_record_status(shared, job_id, "error", Some(("CONVERT_FAILED", &msg)));
            emit_status(
                shared,
                job_id,
                &Snapshot::default(),
                DF_STATUS_ERROR,
                Some(("CONVERT_FAILED", &msg)),
            );
        }
    }
}

fn fail_prepare(shared: &Arc<Shared>, job_id: &str, code: &str, msg: &str) {
    if let Some(e) = safe_lock(&shared.jobs).get_mut(job_id) {
        e.phase = Phase::Failed;
        e.start_when_ready = false;
    }
    set_record_status(shared, job_id, "error", Some((code, msg)));
    tracing::error!("[DownloadForge FFI] job {job_id}: {code}: {msg}");
    emit_status(
        shared,
        job_id,
        &Snapshot::default(),
        DF_STATUS_ERROR,
        Some((code, msg)),
    );
    if let Some(queue_name) = shared.scheduler.find_queue_for_job(job_id) {
        let (next_jobs, _retry, drained) = shared.scheduler.on_job_failed(&queue_name, job_id);
        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            start_queued(shared, &handle, &queue_name, next_jobs);
        }
        if let Some(action) = drained {
            notify_queue_finished(shared, &queue_name, action);
        }
    }
}

/// True when `name` ends in a real file extension ("clip.mkv"), not in the tail of a title with
/// a dot ("001 - Ep. 1 Pilot", whose `Path::extension()` is " 1 Pilot").
fn has_media_extension(name: &str) -> bool {
    Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| (1..=5).contains(&e.len()) && e.chars().all(|c| c.is_ascii_alphanumeric()))
}

async fn resolve_instagram_media(
    http_client: &HttpClient,
    page: &str,
    base_url: &str,
    headers: &HashMap<String, String>,
    public_only: bool,
) -> Result<download_ytdlp::instagram::InstagramPost, (String, String)> {
    let code = download_ytdlp::instagram::shortcode(page).ok_or_else(|| {
        (
            "RESOLVE_FAILED".to_string(),
            "Invalid Instagram URL".to_string(),
        )
    })?;
    let mid = download_ytdlp::instagram::media_id(code).ok_or_else(|| {
        (
            "RESOLVE_FAILED".to_string(),
            "Invalid Instagram shortcode".to_string(),
        )
    })?;
    let api_url = format!("{base_url}/api/v1/media/{mid}/info/");
    let parsed =
        url::Url::parse(&api_url).map_err(|e| ("RESOLVE_FAILED".to_string(), e.to_string()))?;
    if public_only {
        http_client
            .check_public(&parsed)
            .await
            .map_err(|e| ("POLICY_BLOCKED".to_string(), e.to_string()))?;
    }
    let client = http_client.raw_client(public_only);
    let mut req = client
        .get(parsed)
        .header(
            "User-Agent",
            "Mozilla/5.0 (Linux; Android 15) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0 Mobile Safari/537.36",
        )
        .header("X-IG-App-ID", "936619743392459")
        .header("Accept", "application/json")
        .header("Referer", format!("https://www.instagram.com/p/{code}/"))
        .timeout(std::time::Duration::from_secs(25));

    if let Some(cookie) = headers.get("Cookie").or_else(|| headers.get("cookie")) {
        req = req.header("Cookie", cookie);
        if let Some(pos) = cookie.find("csrftoken=") {
            let sub = &cookie[pos + 10..];
            let token = sub.split(';').next().unwrap_or("").trim();
            if !token.is_empty() {
                req = req.header("X-CSRFToken", token);
            }
        }
    }

    let resp = req.send().await.map_err(|e| {
        (
            "RESOLVE_FAILED".to_string(),
            format!("Instagram request failed: {e}"),
        )
    })?;

    let status = resp.status();
    if !status.is_success() {
        if status.as_u16() == 401 || status.as_u16() == 403 {
            return Err((
                "LOGIN_REQUIRED".to_string(),
                format!(
                    "Instagram login required (HTTP {}). Use --cookies or Site Logins",
                    status.as_u16()
                ),
            ));
        }
        return Err((
            "RESOLVE_FAILED".to_string(),
            format!("Instagram API returned HTTP {}", status.as_u16()),
        ));
    }

    let text = resp.text().await.map_err(|e| {
        (
            "RESOLVE_FAILED".to_string(),
            format!("Failed to read Instagram response: {e}"),
        )
    })?;

    download_ytdlp::instagram::parse_media_info(&text, code)
        .map_err(|e| ("RESOLVE_FAILED".to_string(), e.to_string()))
}

/// Resolves a page with yt-dlp when the job came from one (P7-6). A first resolution turns a
/// `Resolve` job into a `Plain` or `Adaptive` one. On a retry of an already resolved job (its
/// media URLs expired), the fresh URLs refresh the tracks in place, keeping their bytes (P7-9).
/// Returns the job's kind and whether its tracks are already prepared.
async fn resolve_step(
    shared: &Arc<Shared>,
    job_id: &str,
    kind: JobKind,
) -> Result<(JobKind, bool), (String, String)> {
    let stored = shared.storage.lock().ok().and_then(|s| {
        let page = s.resolved_source(job_id).ok().flatten()?;
        Some((page, s.resolved_format(job_id).ok().flatten()))
    });
    let Some((page, format)) = stored else {
        return Ok((kind, false));
    };
    let (spec, retry) = match &kind {
        JobKind::Resolve(s) => (s.clone(), false),
        JobKind::Plain(p) => (
            resolve_spec_of(&p.dir, &p.filename, p.connections, p.auth.as_ref(), format),
            true,
        ),
        JobKind::Adaptive {
            video,
            output_dir,
            output_name,
            ..
        } => (
            resolve_spec_of(
                output_dir,
                output_name,
                video.connections,
                video.auth.as_ref(),
                format,
            ),
            true,
        ),
        _ => return Ok((kind, false)),
    };
    let configured = shared
        .storage
        .lock()
        .ok()
        .and_then(|s| s.get_setting_or_default("ytdlp.path").ok())
        .unwrap_or_default();
    let configured = (!configured.trim().is_empty()).then(|| PathBuf::from(configured.trim()));
    let bin = download_ytdlp::find(configured.as_deref()).ok_or_else(|| {
        (
            "YTDLP_MISSING".to_string(),
            download_ytdlp::YtdlpError::NotInstalled.to_string(),
        )
    })?;
    // A browser page is a URL from outside (A5.15): yt-dlp itself fetches it, so it must be
    // public before yt-dlp runs (only the media URLs it returned were checked).
    if spec.public_only {
        let parsed =
            url::Url::parse(&page).map_err(|e| ("RESOLVE_FAILED".to_string(), e.to_string()))?;
        shared
            .http_client
            .check_public(&parsed)
            .await
            .map_err(|e| ("POLICY_BLOCKED".to_string(), e.to_string()))?;
    }
    let page_host = url::Url::parse(&page)
        .ok()
        .and_then(|u| u.host_str().map(str::to_ascii_lowercase));
    let proxy = shared.http_client.proxy();
    let proxy_url = proxy.proxy_url();
    // Fail closed (P9-0): a manual proxy that cannot be expressed as `--proxy` must not turn
    // into a direct connection.
    if matches!(proxy, download_http::ProxyConfig::Manual(_)) && proxy_url.is_none() {
        return Err((
            "PROXY_INVALID".to_string(),
            "the manual proxy setting is not usable; fix it in Options > Proxy".to_string(),
        ));
    }
    let ytdlp_res = download_ytdlp::resolve_with_proxy(
        &bin,
        &page,
        spec.format.as_deref(),
        proxy_url.as_deref(),
        std::time::Duration::from_secs(120),
    )
    .await;

    let r = match ytdlp_res {
        Ok(res) => res,
        Err(e) => {
            let msg = e.to_string();
            let is_instagram = download_ytdlp::instagram::shortcode(&page).is_some();
            if is_instagram
                && (msg
                    .to_lowercase()
                    .contains("there is no video in this post")
                    || msg.to_lowercase().contains("no video"))
            {
                let base = shared
                    .storage
                    .lock()
                    .ok()
                    .and_then(|s| s.get_setting_or_default("instagram.api_base").ok())
                    .unwrap_or_default();
                let base_url = if base.trim().is_empty() {
                    std::env::var("DOWNLOADFORGE_INSTAGRAM_API_BASE")
                        .unwrap_or_else(|_| "https://www.instagram.com".to_string())
                } else {
                    base.trim().to_string()
                };
                match resolve_instagram_media(
                    &shared.http_client,
                    &page,
                    &base_url,
                    &spec.headers,
                    spec.public_only,
                )
                .await
                {
                    Ok(ig_post) => {
                        let item0 = &ig_post.items[0];
                        let mut ig_headers = HashMap::new();
                        ig_headers.insert(
                            "User-Agent".to_string(),
                            "Mozilla/5.0 (Linux; Android 15) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0 Mobile Safari/537.36".to_string(),
                        );
                        ig_headers.insert(
                            "Referer".to_string(),
                            "https://www.instagram.com/".to_string(),
                        );

                        // A retry resolves the post again (P7-9): its other items already
                        // exist as jobs and must not be added a second time.
                        let siblings_exist = shared
                            .storage
                            .lock()
                            .ok()
                            .and_then(|s| s.has_children(job_id).ok())
                            .unwrap_or(false);
                        if ig_post.items.len() > 1 && !siblings_exist {
                            for item in ig_post.items.iter().skip(1) {
                                let sibling_id = Uuid::new_v4().to_string();
                                let sibling_rec = download_storage::DownloadRecord {
                                    id: sibling_id.clone(),
                                    kind: download_storage::DownloadKind::Plain,
                                    parent_id: Some(job_id.to_string()),
                                    url: item.url.clone(),
                                    filename: item.filename.clone(),
                                    directory: spec.dir.to_string_lossy().to_string(),
                                    category: match item.kind {
                                        download_ytdlp::instagram::InstagramItemKind::Audio => {
                                            "Music".to_string()
                                        }
                                        download_ytdlp::instagram::InstagramItemKind::Video => {
                                            "Video".to_string()
                                        }
                                        download_ytdlp::instagram::InstagramItemKind::Photo => {
                                            "Other".to_string()
                                        }
                                    },
                                    connections: spec.connections as u32,
                                    total_bytes: None,
                                    status: "queued".to_string(),
                                    validator: None,
                                    ranges: true,
                                    safe_headers_json: String::new(),
                                    public_only: spec.public_only,
                                    error_code: None,
                                    error_message: None,
                                    final_path: None,
                                    created_at: iso8601_now(),
                                    updated_at: iso8601_now(),
                                    completed_at: None,
                                    speed_limit: 0,
                                    file_exists_policy: None,
                                    queue_name: None,
                                };
                                if let Ok(storage) = shared.storage.lock() {
                                    let _ = storage.upsert_download(&sibling_rec);
                                }
                                let sibling_auth = Some(RequestAuth {
                                    custom_headers: ig_headers.clone(),
                                    public_only: spec.public_only,
                                    ..Default::default()
                                });
                                let sibling_spec = PlainSpec {
                                    url: item.url.clone(),
                                    filename: item.filename.clone(),
                                    dir: spec.dir.clone(),
                                    connections: spec.connections,
                                    auth: sibling_auth,
                                };
                                safe_lock(&shared.jobs).insert(
                                    sibling_id.clone(),
                                    JobEntry {
                                        kind: JobKind::Plain(sibling_spec),
                                        phase: Phase::Preparing,
                                        start_when_ready: true,
                                        speed_limit: None,
                                        file_exists_policy: None,
                                    },
                                );
                                spawn_prepare(
                                    Arc::clone(shared),
                                    &tokio::runtime::Handle::current(),
                                    sibling_id,
                                );
                            }
                        }

                        let ext = download_ytdlp::instagram::extension_of(
                            &item0.url,
                            if item0.kind == download_ytdlp::instagram::InstagramItemKind::Video {
                                "mp4"
                            } else {
                                "jpg"
                            },
                        );
                        let title = if ig_post.items.len() > 1 {
                            item0
                                .filename
                                .strip_suffix(&format!(".{ext}"))
                                .unwrap_or(&item0.filename)
                                .to_string()
                        } else {
                            ig_post.title.clone()
                        };

                        download_ytdlp::Resolved {
                            title,
                            ext: ext.clone(),
                            video: download_ytdlp::Track {
                                url: item0.url.clone(),
                                headers: ig_headers,
                                ext,
                                filesize: None,
                            },
                            audio: None,
                        }
                    }
                    Err(ig_err) => return Err(ig_err),
                }
            } else {
                let lower = msg.to_lowercase();
                if lower.contains("unavailable")
                    || lower.contains("private")
                    || lower.contains("deleted")
                    || lower.contains("not available")
                    || lower.contains("geo-restricted")
                    || lower.contains("login")
                {
                    return Err(("SKIPPED".to_string(), format!("Skipped: {msg}")));
                } else {
                    return Err(("RESOLVE_FAILED".to_string(), msg));
                }
            }
        }
    };

    // yt-dlp's headers plus the browser's; the job's public_only policy covers the media URLs
    // too (checked on every request, A5.15).
    let auth_for = |t: &download_ytdlp::Track| {
        let mut headers = browser_headers_for(&spec.headers, page_host.as_deref(), &t.url);
        for (k, v) in &t.headers {
            if !is_blocked_forward_header(k) {
                headers.insert(k.clone(), v.clone());
            }
        }
        Some(RequestAuth {
            custom_headers: headers,
            public_only: spec.public_only,
            ..Default::default()
        })
    };
    let name = if spec.filename.trim().is_empty() {
        download_files::sanitize_filename(&format!("{}.{}", r.title, r.ext))
    } else if !has_media_extension(&spec.filename) && !r.ext.trim().is_empty() {
        format!("{}.{}", spec.filename, r.ext)
    } else {
        spec.filename.clone()
    };
    let new_kind = match &r.audio {
        None => JobKind::Plain(PlainSpec {
            url: r.video.url.clone(),
            filename: name.clone(),
            dir: spec.dir.clone(),
            connections: spec.connections,
            auth: auth_for(&r.video),
        }),
        Some(a) => {
            let track = |t: &download_ytdlp::Track, suffix: &str| PlainSpec {
                url: t.url.clone(),
                filename: format!("{name}.{suffix}.part"),
                dir: spec.dir.clone(),
                connections: spec.connections,
                auth: auth_for(t),
            };
            JobKind::Adaptive {
                video: track(&r.video, "video"),
                audio: track(a, "audio"),
                video_job_id: format!("{job_id}-v"),
                audio_job_id: format!("{job_id}-a"),
                output_dir: spec.dir.clone(),
                output_name: name.clone(),
            }
        }
    };

    if retry {
        // Same shape as before: refresh each track in place (keeps bytes, detects a changed
        // file through its validator); prepare tracks the engine never got to.
        let tracks: Vec<(String, PlainSpec, Option<String>)> = match (&kind, &new_kind) {
            (JobKind::Plain(_), JobKind::Plain(p)) => vec![(job_id.to_string(), p.clone(), None)],
            (
                JobKind::Adaptive { .. },
                JobKind::Adaptive {
                    video,
                    audio,
                    video_job_id,
                    audio_job_id,
                    ..
                },
            ) => vec![
                (video_job_id.clone(), video.clone(), Some(job_id.to_string())),
                (audio_job_id.clone(), audio.clone(), Some(job_id.to_string())),
            ],
            _ => {
                return Err((
                    "RESOLVE_FAILED".into(),
                    "the page now offers a different kind of stream; delete the download and add it again".into(),
                ))
            }
        };
        for (eid, t, parent) in tracks {
            if shared.engine.get_job(&eid).await.is_some() {
                shared
                    .engine
                    .refresh_job_url(&eid, &t.url, t.auth.clone())
                    .await
                    .map_err(|e| (e.code(), e.to_string()))?;
            } else {
                spec_job_with_parent(&shared.engine, &eid, parent, &t)
                    .await
                    .map_err(|e| (e.code(), e.to_string()))?;
            }
        }
    }
    if let Some(e) = safe_lock(&shared.jobs).get_mut(job_id) {
        e.kind = new_kind.clone();
    }
    if let Ok(storage) = shared.storage.lock() {
        if let Ok(Some(mut rec)) = storage.get_download(job_id) {
            match &new_kind {
                JobKind::Adaptive { video, audio, .. } => {
                    rec.kind = download_storage::DownloadKind::Adaptive;
                    rec.url = format!("{} | {}", video.url, audio.url);
                }
                JobKind::Plain(p) => rec.url = p.url.clone(),
                _ => {}
            }
            rec.filename = name;
            rec.updated_at = iso8601_now();
            let _ = storage.upsert_download(&rec);
        }
    }
    Ok((new_kind, retry))
}

/// The browser's headers for a media URL yt-dlp returned. Its cookies belong to the page's
/// host: media on another host does not get them (a page can name any server as its video).
fn browser_headers_for(
    headers: &HashMap<String, String>,
    page_host: Option<&str>,
    media_url: &str,
) -> HashMap<String, String> {
    let media_host = url::Url::parse(media_url)
        .ok()
        .and_then(|u| u.host_str().map(str::to_ascii_lowercase));
    let mut h = headers.clone();
    if media_host.as_deref() != page_host {
        h.retain(|k, _| !k.eq_ignore_ascii_case("cookie"));
    }
    h
}

fn resolve_spec_of(
    dir: &Path,
    name: &str,
    connections: usize,
    auth: Option<&RequestAuth>,
    format: Option<String>,
) -> ResolveSpec {
    ResolveSpec {
        dir: dir.to_path_buf(),
        filename: name.to_string(),
        connections,
        public_only: auth.is_some_and(|a| a.public_only),
        headers: auth.map(|a| a.custom_headers.clone()).unwrap_or_default(),
        format,
    }
}

/// Registers the job as active and runs it. Caller must hold no locks.
fn spawn_run(shared: Arc<Shared>, rt: &tokio::runtime::Handle, job_id: String) {
    let active = {
        let mut map = safe_lock(&shared.active_jobs);
        if map.contains_key(&job_id) {
            return;
        }
        let a = Arc::new(ActiveJob {
            cancel_token: CancellationToken::new(),
            stop_mode: AtomicU8::new(DF_STATUS_PAUSED as u8),
            resume_requested: AtomicBool::new(false),
        });
        map.insert(job_id.clone(), Arc::clone(&a));
        a
    };
    let kind = match shared
        .jobs
        .lock()
        .ok()
        .and_then(|m| m.get(&job_id).map(|e| e.kind.clone()))
    {
        Some(k) => k,
        None => {
            safe_lock(&shared.active_jobs).remove(&job_id);
            return;
        }
    };
    let rt2 = rt.clone();
    rt.spawn(async move {
        let token = active.cancel_token.clone();
        let (outcome, last) = match kind {
            JobKind::Plain(_) => run_plain(&shared, &job_id, token.clone()).await,
            JobKind::Adaptive {
                video_job_id,
                audio_job_id,
                output_dir,
                output_name,
                ..
            } => {
                let output = Output {
                    dir: output_dir,
                    name: output_name,
                };
                run_adaptive(
                    &shared,
                    &job_id,
                    &video_job_id,
                    &audio_job_id,
                    output,
                    token.clone(),
                )
                .await
            }
            JobKind::Sabr(Some(d)) => run_sabr(&shared, &job_id, d, token.clone()).await,
            JobKind::Sabr(None) => (
                Outcome::Failed(
                    "SESSION_EXPIRED".into(),
                    "SABR streaming sessions cannot be resumed after restart".into(),
                ),
                Snapshot::default(),
            ),
            JobKind::Hls(Some(d)) => run_hls(&shared, &job_id, d, token.clone()).await,
            JobKind::Hls(None) => (
                Outcome::Failed(
                    "SESSION_EXPIRED".into(),
                    "HLS streams cannot be resumed without playlist context".into(),
                ),
                Snapshot::default(),
            ),
            JobKind::Dash(Some(d)) => run_dash(&shared, &job_id, d, token.clone()).await,
            JobKind::Ftp(job, public_only) => {
                run_ftp(&shared, &job_id, job, public_only, token.clone()).await
            }
            JobKind::Resolve(_) => (
                Outcome::Failed(
                    "RESOLVE_FAILED".into(),
                    "the page was not resolved yet; start the download again".into(),
                ),
                Snapshot::default(),
            ),
            #[cfg(feature = "torrent")]
            JobKind::Torrent { source, dir } => {
                run_torrent(&shared, &job_id, &source, &dir, token.clone()).await
            }
            #[cfg(not(feature = "torrent"))]
            JobKind::Torrent { .. } => (
                Outcome::Failed(
                    "TORRENT_UNSUPPORTED".into(),
                    "this build of DownloadForge has no torrent support".into(),
                ),
                Snapshot::default(),
            ),
            JobKind::Dash(None) => (
                Outcome::Failed(
                    "SESSION_EXPIRED".into(),
                    "DASH streams cannot be resumed without MPD context".into(),
                ),
                Snapshot::default(),
            ),
        };
        let cancelled = token.is_cancelled() || matches!(outcome, Outcome::Cancelled);
        if matches!(outcome, Outcome::Done) && !cancelled {
            finish_conversion(&shared, &job_id).await;
        }
        match &outcome {
            _ if cancelled => {
                let mode = active.stop_mode.load(Ordering::SeqCst) as c_int;
                emit_status(&shared, &job_id, &last, mode, None);
            }
            Outcome::Failed(code, msg) => {
                emit_status(&shared, &job_id, &last, DF_STATUS_ERROR, Some((code, msg)))
            }
            Outcome::Done | Outcome::Cancelled | Outcome::Requeued => {}
        }
        safe_lock(&shared.active_jobs).remove(&job_id);
        if matches!(outcome, Outcome::Requeued) && !cancelled {
            spawn_prepare(shared, &rt2, job_id);
        } else if cancelled && active.resume_requested.load(Ordering::SeqCst) {
            spawn_run(shared, &rt2, job_id);
        } else if !cancelled {
            // The job may have run inside its queue or been started by hand while it waited;
            // either way the queue learns the result (and never runs a finished job again).
            if let Some(queue_name) = shared.scheduler.find_queue_for_job(&job_id) {
                let (next_jobs, drained) = match &outcome {
                    Outcome::Done => shared.scheduler.on_job_completed(&queue_name, &job_id),
                    Outcome::Failed(_, _) => {
                        let (next, _retry, act) =
                            shared.scheduler.on_job_failed(&queue_name, &job_id);
                        (next, act)
                    }
                    Outcome::Cancelled | Outcome::Requeued => (Vec::new(), None),
                };
                start_queued(&shared, &rt2, &queue_name, next_jobs);
                if let Some(action) = drained {
                    notify_queue_finished(&shared, &queue_name, action);
                }
            }
        }
    });
}

/// Pushes the UI's per-job overrides into the engine job. Runs inside the run task, after the
/// probe created the engine job and before the transfer starts, so nothing races with it.
async fn apply_job_overrides(shared: &Arc<Shared>, job_id: &str) {
    let (limit, policy) = shared
        .jobs
        .lock()
        .ok()
        .and_then(|m| m.get(job_id).map(|e| (e.speed_limit, e.file_exists_policy)))
        .unwrap_or_default();
    if let Some(kbps) = limit {
        shared.engine.set_job_speed_limit(job_id, kbps).await;
    }
    if policy.is_some() {
        shared
            .engine
            .set_job_file_exists_policy(job_id, policy)
            .await;
    }
}

async fn run_plain(
    shared: &Arc<Shared>,
    job_id: &str,
    token: CancellationToken,
) -> (Outcome, Snapshot) {
    let (tx, rx) = mpsc::channel(256);
    let fwd = spawn_forwarder(Arc::clone(shared), job_id.to_string(), rx);
    apply_job_overrides(shared, job_id).await;
    let res = shared.engine.start_download(job_id, token, tx).await;
    let last = fwd.await.unwrap_or_default();
    (
        res.map_or_else(|e| engine_failure(&e), |_| Outcome::Done),
        last,
    )
}

struct Output {
    dir: PathBuf,
    name: String,
}

async fn run_adaptive(
    shared: &Arc<Shared>,
    job_id: &str,
    v_id: &str,
    a_id: &str,
    output: Output,
    token: CancellationToken,
) -> (Outcome, Snapshot) {
    if let Ok(storage) = shared.storage.lock() {
        if let Ok(Some(mut r)) = storage.get_download(job_id) {
            r.status = "downloading".to_string();
            r.updated_at = iso8601_now();
            let _ = storage.upsert_download(&r);
        }
    }
    // One child token for the pair: if either track fails, the other stops too.
    let pair = token.child_token();
    let (v_tx, mut v_rx) = mpsc::channel::<ProgressEvent>(256);
    let (a_tx, mut a_rx) = mpsc::channel::<ProgressEvent>(256);
    let sh = Arc::clone(shared);
    let jid = job_id.to_string();
    let aggregator = tokio::spawn(async move {
        let (mut v, mut a): (Option<ProgressEvent>, Option<ProgressEvent>) = (None, None);
        let (mut v_open, mut a_open) = (true, true);
        let mut combined = Snapshot::default();
        while v_open || a_open {
            tokio::select! {
                e = v_rx.recv(), if v_open => match e { Some(e) => v = Some(e), None => v_open = false },
                e = a_rx.recv(), if a_open => match e { Some(e) => a = Some(e), None => a_open = false },
            }
            let total = v.as_ref().and_then(|e| e.total_bytes).unwrap_or(0)
                + a.as_ref().and_then(|e| e.total_bytes).unwrap_or(0);
            let downloaded = v.as_ref().map_or(0, |e| e.downloaded_bytes)
                + a.as_ref().map_or(0, |e| e.downloaded_bytes);
            let speed = v.as_ref().map_or(0, |e| e.speed_bytes_per_sec)
                + a.as_ref().map_or(0, |e| e.speed_bytes_per_sec);
            let active = v.as_ref().map_or(0, |e| e.active_connections)
                + a.as_ref().map_or(0, |e| e.active_connections);
            combined = Snapshot {
                total,
                downloaded,
                percent: if total > 0 {
                    downloaded as f64 / total as f64 * 100.0
                } else {
                    0.0
                },
                segments: v.as_ref().map(|e| e.segments.clone()).unwrap_or_default(),
                filename: None,
                final_path: None,
            };
            let any_terminal = v.as_ref().is_some_and(|e| is_terminal(e.status))
                || a.as_ref().is_some_and(|e| is_terminal(e.status));
            if !any_terminal {
                emit(
                    &sh,
                    &jid,
                    &Report {
                        snap: &combined,
                        speed,
                        status: DF_STATUS_DOWNLOADING,
                        active: active as u32,
                        error: None,
                    },
                );
            }
        }
        combined
    });

    let run = |id: String, tx: mpsc::Sender<ProgressEvent>| {
        let (engine, pair) = (shared.engine.clone(), pair.clone());
        async move {
            let r = engine.start_download(&id, pair.clone(), tx).await;
            if matches!(&r, Err(e) if !matches!(e, EngineError::Cancelled)) {
                pair.cancel();
            }
            r
        }
    };
    let (v_res, a_res) = tokio::join!(run(v_id.to_string(), v_tx), run(a_id.to_string(), a_tx));
    let last = aggregator.await.unwrap_or_default();

    let (v_path, a_path) = match (v_res, a_res) {
        (Ok(v), Ok(a)) => (v, a),
        (v, a) => {
            if token.is_cancelled() {
                if let Ok(storage) = shared.storage.lock() {
                    if let Ok(Some(mut r)) = storage.get_download(job_id) {
                        r.status = "paused".to_string();
                        r.updated_at = iso8601_now();
                        let _ = storage.upsert_download(&r);
                    }
                }
                return (Outcome::Cancelled, last);
            }
            // Report the first real failure (not the sibling's induced cancellation).
            let err = [v.err(), a.err()]
                .into_iter()
                .flatten()
                .find(|e| !matches!(e, EngineError::Cancelled));
            let outcome = err.map_or(Outcome::Cancelled, |e| engine_failure(&e));
            if let Outcome::Failed(ref code, ref msg) = outcome {
                if let Ok(storage) = shared.storage.lock() {
                    if let Ok(Some(mut r)) = storage.get_download(job_id) {
                        r.status = "error".to_string();
                        r.error_code = Some(code.clone());
                        r.error_message = Some(msg.clone());
                        r.updated_at = iso8601_now();
                        let _ = storage.upsert_download(&r);
                    }
                }
            }
            return (outcome, last);
        }
    };

    let assembling = Snapshot {
        percent: 99.0,
        ..last.clone()
    };
    emit_status(shared, job_id, &assembling, DF_STATUS_ASSEMBLING, None);
    // Resolve the final name only now, so an existing file is never overwritten.
    let output = download_files::resolve_unique_path(&output.dir, &output.name).await;
    let out = output.clone();
    let (vp, ap) = (v_path.clone(), a_path.clone());
    let muxed = tokio::task::spawn_blocking(move || mux_video_and_audio(&vp, &ap, &out)).await;
    match muxed {
        Ok(Ok(())) => {
            let _ = std::fs::remove_file(&v_path);
            let _ = std::fs::remove_file(&a_path);
            let size = std::fs::metadata(&output).map(|m| m.len()).unwrap_or(0);
            // The record first, then the event: a UI that reacts to Complete reads a finished
            // record, and the event carries the muxed file's path (it had none).
            if let Ok(storage) = shared.storage.lock() {
                if let Ok(Some(mut r)) = storage.get_download(job_id) {
                    r.status = "complete".to_string();
                    r.final_path = Some(output.to_string_lossy().to_string());
                    if let Some(n) = output.file_name() {
                        r.filename = n.to_string_lossy().into_owned();
                    }
                    r.total_bytes = Some(size);
                    r.error_code = None;
                    r.error_message = None;
                    r.completed_at = Some(iso8601_now());
                    r.updated_at = iso8601_now();
                    let _ = storage.upsert_download(&r);
                }
            }
            let done = Snapshot {
                total: size,
                downloaded: size,
                percent: 100.0,
                segments: last.segments.clone(),
                filename: output.file_name().map(|n| n.to_string_lossy().into_owned()),
                final_path: Some(output.to_string_lossy().into_owned()),
            };
            emit_status(shared, job_id, &done, DF_STATUS_COMPLETE, None);
            // The tracks skipped the hooks (they are intermediate); the muxed file gets them.
            shared.engine.run_post_download_hooks(&output).await;
            (Outcome::Done, done)
        }
        Ok(Err(e)) => {
            if let Ok(storage) = shared.storage.lock() {
                if let Ok(Some(mut r)) = storage.get_download(job_id) {
                    r.status = "error".to_string();
                    r.error_code = Some("MUX_FAILED".to_string());
                    r.error_message = Some(e.to_string());
                    r.updated_at = iso8601_now();
                    let _ = storage.upsert_download(&r);
                }
            }
            (Outcome::Failed("MUX_FAILED".into(), e.to_string()), last)
        }
        Err(e) => {
            if let Ok(storage) = shared.storage.lock() {
                if let Ok(Some(mut r)) = storage.get_download(job_id) {
                    r.status = "error".to_string();
                    r.error_code = Some("MUX_FAILED".to_string());
                    r.error_message = Some(e.to_string());
                    r.updated_at = iso8601_now();
                    let _ = storage.upsert_download(&r);
                }
            }
            (Outcome::Failed("MUX_FAILED".into(), e.to_string()), last)
        }
    }
}

async fn run_sabr(
    shared: &Arc<Shared>,
    job_id: &str,
    d: Arc<download_sabr::SabrDownloader>,
    token: CancellationToken,
) -> (Outcome, Snapshot) {
    let public_only = if let Ok(storage) = shared.storage.lock() {
        if let Ok(Some(mut r)) = storage.get_download(job_id) {
            r.status = "downloading".to_string();
            r.updated_at = iso8601_now();
            let _ = storage.upsert_download(&r);
            r.public_only
        } else {
            false
        }
    } else {
        false
    };
    let (tx, rx) = mpsc::channel(256);
    let fwd = spawn_forwarder(Arc::clone(shared), job_id.to_string(), rx);
    let res = d
        .execute_with_policy(
            &shared.http_client,
            job_id,
            &shared.parts_dir,
            token,
            tx,
            public_only,
        )
        .await;
    let last = fwd.await.unwrap_or_default();
    let outcome = match res {
        Ok(final_path) => {
            let size = std::fs::metadata(&final_path).map(|m| m.len()).unwrap_or(0);
            if let Ok(storage) = shared.storage.lock() {
                if let Ok(Some(mut r)) = storage.get_download(job_id) {
                    r.status = "complete".to_string();
                    r.filename = final_path
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or(r.filename);
                    r.final_path = Some(final_path.to_string_lossy().to_string());
                    r.total_bytes = Some(size);
                    r.completed_at = Some(iso8601_now());
                    r.updated_at = iso8601_now();
                    let _ = storage.upsert_download(&r);
                }
            }
            Outcome::Done
        }
        Err(download_sabr::SabrStreamError::Cancelled) => {
            if let Ok(storage) = shared.storage.lock() {
                if let Ok(Some(mut r)) = storage.get_download(job_id) {
                    r.status = "paused".to_string();
                    r.updated_at = iso8601_now();
                    let _ = storage.upsert_download(&r);
                }
            }
            Outcome::Cancelled
        }
        Err(download_sabr::SabrStreamError::Blocked) => {
            if let Ok(storage) = shared.storage.lock() {
                if let Ok(Some(mut r)) = storage.get_download(job_id) {
                    r.status = "error".to_string();
                    r.error_code = Some("POLICY_BLOCKED".to_string());
                    r.error_message =
                        Some("SABR streaming URL blocked by public_only policy".to_string());
                    r.updated_at = iso8601_now();
                    let _ = storage.upsert_download(&r);
                }
            }
            Outcome::Failed(
                "POLICY_BLOCKED".into(),
                "SABR streaming URL blocked by public_only policy".into(),
            )
        }
        Err(
            ref e @ (download_sabr::SabrStreamError::NoMedia(_)
            | download_sabr::SabrStreamError::ServerSabrError(..)
            | download_sabr::SabrStreamError::HttpStatus(403)),
        ) if sabr_to_ytdlp(shared, job_id, d.session()) => {
            tracing::warn!(
                "[download-ffi] YouTube stream failed ({e}); job {job_id} continues through yt-dlp"
            );
            Outcome::Requeued
        }
        Err(e) => {
            if let Ok(storage) = shared.storage.lock() {
                if let Ok(Some(mut r)) = storage.get_download(job_id) {
                    r.status = "error".to_string();
                    r.error_code = Some("SABR_ERROR".to_string());
                    r.error_message = Some(e.to_string());
                    r.updated_at = iso8601_now();
                    let _ = storage.upsert_download(&r);
                }
            }
            Outcome::Failed("SABR_ERROR".into(), e.to_string())
        }
    };
    (outcome, last)
}

/// YouTube's SABR stream refused us (no media / "reload player"): when yt-dlp is installed, turn
/// the job into a yt-dlp resolve of the same video at the height the user picked (ADR-0004:
/// yt-dlp extracts, the engine downloads). Returns false when yt-dlp is missing or the job is gone.
fn sabr_to_ytdlp(
    shared: &Arc<Shared>,
    job_id: &str,
    session: &download_sabr::NormalizedSabrSession,
) -> bool {
    let configured = shared
        .storage
        .lock()
        .ok()
        .and_then(|s| s.get_setting_or_default("ytdlp.path").ok())
        .unwrap_or_default();
    let configured = (!configured.trim().is_empty()).then(|| PathBuf::from(configured.trim()));
    let enabled = shared
        .storage
        .lock()
        .ok()
        .and_then(|s| s.get_setting_or_default("ytdlp.youtube_fallback").ok())
        .is_none_or(|v| v.trim() != "false");
    if !enabled || download_ytdlp::find(configured.as_deref()).is_none() {
        return false;
    }
    // A SABR job runs on one connection; the yt-dlp tracks use the user's default.
    let connections = shared
        .storage
        .lock()
        .ok()
        .and_then(|s| {
            s.get_setting_or_default("connection.max_connections_per_download")
                .ok()
        })
        .and_then(|v| v.trim().parse::<usize>().ok())
        .unwrap_or(8)
        .clamp(1, 32);
    let page = format!("https://www.youtube.com/watch?v={}", session.video_id);
    let format = match &session.video_format {
        Some(v) => match v.height {
            // H.264 + AAC first (plays everywhere, like the "MP4" the menu shows), then any codec.
            Some(h) => format!(
                "bv*[height<={h}][vcodec^=avc1]+ba[ext=m4a]/bv*[height<={h}]+ba/b[height<={h}]/bv*+ba/b"
            ),
            None => "bv*[vcodec^=avc1]+ba[ext=m4a]/bv*+ba/b".to_string(),
        },
        None => "ba[ext=m4a]/ba/b".to_string(),
    };
    let spec = {
        let Ok(storage) = shared.storage.lock() else {
            return false;
        };
        let Ok(Some(mut r)) = storage.get_download(job_id) else {
            return false;
        };
        if storage
            .set_resolved_source(job_id, &page, Some(&format))
            .is_err()
        {
            return false;
        }
        r.kind = download_storage::DownloadKind::Plain;
        r.connections = connections as u32;
        r.url = page.clone();
        r.status = "probing".to_string();
        r.error_code = None;
        r.error_message = None;
        r.updated_at = iso8601_now();
        let _ = storage.upsert_download(&r);
        ResolveSpec {
            dir: PathBuf::from(&r.directory),
            filename: r.filename.clone(),
            connections,
            public_only: r.public_only,
            headers: HashMap::new(),
            format: Some(format),
        }
    };
    let mut jobs = safe_lock(&shared.jobs);
    let Some(entry) = jobs.get_mut(job_id) else {
        return false;
    };
    entry.kind = JobKind::Resolve(spec);
    entry.phase = Phase::Preparing;
    entry.start_when_ready = true;
    true
}

/// Runs an FTP/FTPS job (P7-3) with the current Site Manager login and file-exists policy.
async fn run_ftp(
    shared: &Arc<Shared>,
    job_id: &str,
    mut job: download_ftp::FtpJob,
    public_only: bool,
    token: CancellationToken,
) -> (Outcome, Snapshot) {
    if let Ok(target) = download_ftp::Target::parse(&job.url, None) {
        if let Ok(storage) = shared.storage.lock() {
            if let Ok(Some(c)) = storage.find_credential_for_host(&target.host) {
                let c = with_secret_password(shared.secrets.as_ref(), c);
                job.site_login = Some((c.username, c.password));
            }
        }
    }
    job.file_exists = shared
        .jobs
        .lock()
        .ok()
        .and_then(|m| m.get(job_id).and_then(|e| e.file_exists_policy))
        .unwrap_or_else(|| shared.engine.file_exists_policy());
    set_record_status(shared, job_id, "downloading", None);
    let (tx, rx) = mpsc::channel(256);
    let fwd = spawn_forwarder(Arc::clone(shared), job_id.to_string(), rx);
    let mut opts = download_ftp::ClientOptions::new(public_only);
    // P7-4: FTP follows a configured SOCKS5 proxy (an HTTP proxy cannot carry FTP).
    opts.socks = shared
        .http_client
        .proxy()
        .socks5()
        .map(|m| download_ftp::Socks5 {
            host: m.host.clone(),
            port: m.port,
            username: m.username.clone(),
            password: m.password.clone(),
            bypass: m.bypass.clone(),
        });
    let downloader = download_ftp::FtpDownloader::new(job, opts);
    let res = downloader
        .execute(job_id, &shared.parts_dir, token, tx)
        .await;
    let last = fwd.await.unwrap_or_default();
    let outcome = match res {
        Ok(final_path) => {
            let size = std::fs::metadata(&final_path).map(|m| m.len()).unwrap_or(0);
            if let Ok(storage) = shared.storage.lock() {
                if let Ok(Some(mut r)) = storage.get_download(job_id) {
                    r.status = "complete".to_string();
                    r.filename = final_path
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or(r.filename);
                    r.final_path = Some(final_path.to_string_lossy().to_string());
                    r.total_bytes = Some(size);
                    r.error_code = None;
                    r.error_message = None;
                    r.completed_at = Some(iso8601_now());
                    r.updated_at = iso8601_now();
                    let _ = storage.upsert_download(&r);
                }
            }
            Outcome::Done
        }
        Err(download_ftp::FtpError::Cancelled) => {
            set_record_status(shared, job_id, "paused", None);
            Outcome::Cancelled
        }
        Err(e) => {
            let (code, msg) = (e.code().to_string(), e.to_string());
            set_record_status(shared, job_id, "error", Some((&code, &msg)));
            Outcome::Failed(code, msg)
        }
    };
    (outcome, last)
}

/// Deletes a job's partial files (`<id>.<anything>`) from the parts directory. Job IDs are
/// UUIDs, so the prefix cannot match another job's files.
fn discard_parts(parts_dir: &Path, job_id: &str) {
    if job_id.is_empty() || job_id.contains(['/', '\\']) {
        return;
    }
    let prefix = format!("{job_id}.");
    if let Ok(dir) = std::fs::read_dir(parts_dir) {
        for e in dir.flatten() {
            if e.file_name().to_string_lossy().starts_with(&prefix) {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
}

/// P9-0: a record for a job that never got one (a public-only job blocked at its first probe),
/// so it stays in the list and survives a restart. Only kinds that a restart can rebuild from a
/// record are covered; anything else, and a job that is no longer in the jobs map (deleted),
/// gets no record.
fn fallback_record(
    kind: Option<&JobKind>,
    job_id: &str,
) -> Option<download_storage::DownloadRecord> {
    let (rec_kind, url, filename, dir, connections, public_only) = match kind? {
        JobKind::Plain(s) => (
            download_storage::DownloadKind::Plain,
            s.url.clone(),
            s.filename.clone(),
            s.dir.clone(),
            s.connections as u32,
            s.auth.as_ref().map(|a| a.public_only).unwrap_or(false),
        ),
        JobKind::Ftp(f, p) => (
            download_storage::DownloadKind::Ftp,
            f.url.clone(),
            f.filename.clone(),
            f.dest_dir.clone(),
            f.connections as u32,
            *p,
        ),
        _ => return None,
    };
    Some(download_storage::DownloadRecord {
        id: job_id.to_string(),
        kind: rec_kind,
        parent_id: None,
        url,
        filename,
        directory: dir.to_string_lossy().to_string(),
        category: "Uncategorized".to_string(),
        connections: connections.max(1),
        total_bytes: None,
        status: "error".to_string(),
        validator: None,
        ranges: false,
        safe_headers_json: String::new(),
        public_only,
        error_code: None,
        error_message: None,
        final_path: None,
        created_at: iso8601_now(),
        updated_at: iso8601_now(),
        completed_at: None,
        speed_limit: 0,
        file_exists_policy: None,
        queue_name: None,
    })
}

fn set_record_status(shared: &Shared, job_id: &str, status: &str, error: Option<(&str, &str)>) {
    // Read the job before the storage lock (never hold both).
    let kind = shared
        .jobs
        .lock()
        .ok()
        .and_then(|j| j.get(job_id).map(|e| e.kind.clone()));
    if let Ok(storage) = shared.storage.lock() {
        let mut r = match storage.get_download(job_id) {
            Ok(Some(rec)) => rec,
            _ => match fallback_record(kind.as_ref(), job_id) {
                Some(rec) => rec,
                None => return,
            },
        };
        r.status = status.to_string();
        r.error_code = error.map(|(c, _)| c.to_string());
        r.error_message = error.map(|(_, m)| m.to_string());
        r.updated_at = iso8601_now();
        let _ = storage.upsert_download(&r);
    }
}

fn is_ftp_url(url: &str) -> bool {
    let lower = url.trim_start().to_ascii_lowercase();
    ["ftp://", "ftps://", "ftpes://"]
        .iter()
        .any(|p| lower.starts_with(p))
}

/// Adds an FTP/FTPS job: persisted at once (kind `ftp`) and ready to start; there is no separate
/// probe step, the run itself checks size, modification time and resume support.
fn add_ftp(
    ctx: &EngineContext,
    url: &str,
    filename: &str,
    dest_dir: &str,
    connections: u32,
    public_only: bool,
) -> Result<String, c_int> {
    let target = download_ftp::Target::parse(url, None).map_err(|_| DF_ERR_ENGINE)?;
    let name = if filename.trim().is_empty() {
        target.file_name()
    } else {
        filename.trim().to_string()
    };
    let job = download_ftp::FtpJob {
        url: url.to_string(),
        dest_dir: PathBuf::from(dest_dir),
        filename: download_files::sanitize_filename(&name),
        connections: connections.clamp(1, 16) as usize,
        site_login: None,
        file_exists: download_files::FileExistsPolicy::Rename,
    };
    let job_id = Uuid::new_v4().to_string();
    let sanitized_url = target.sanitized_url();
    // A login typed into the URL becomes a Site Manager entry for the host (unless one exists),
    // with the password in the OS keyring like every other saved password (P7-5): only the
    // sanitized URL is stored. Without a keyring nothing is saved in plain text; the login then
    // lasts for this session only.
    if !target.user.is_empty() && target.user != "anonymous" && !target.pass.is_empty() {
        if let Ok(storage) = ctx.storage.lock() {
            if let Ok(None) = storage.find_credential_for_host(&target.host) {
                let key = download_storage::secrets::site_key(&target.host);
                if ctx.secrets.set(&key, &target.pass).is_ok() {
                    let cred = download_storage::SiteCredential {
                        pattern: target.host.clone(),
                        username: target.user.clone(),
                        password: String::new(),
                        custom_headers_json: None,
                        allow_unencrypted_http: false,
                    };
                    let _ = storage.save_site_credential(&cred);
                }
            }
        }
    }
    let rec = download_storage::DownloadRecord {
        id: job_id.clone(),
        kind: download_storage::DownloadKind::Ftp,
        parent_id: None,
        url: sanitized_url,
        filename: job.filename.clone(),
        directory: dest_dir.to_string(),
        category: String::new(),
        connections: job.connections as u32,
        total_bytes: None,
        status: "queued".to_string(),
        validator: None,
        ranges: true,
        safe_headers_json: String::new(),
        public_only,
        error_code: None,
        error_message: None,
        final_path: None,
        created_at: iso8601_now(),
        updated_at: iso8601_now(),
        completed_at: None,
        speed_limit: 0,
        file_exists_policy: None,
        queue_name: None,
    };
    if let Ok(storage) = ctx.storage.lock() {
        storage.upsert_download(&rec).map_err(|_| DF_ERR_ENGINE)?;
    }
    register(ctx, &job_id, JobKind::Ftp(job, public_only), Phase::Ready);
    Ok(job_id)
}

async fn run_hls(
    shared: &Arc<Shared>,
    job_id: &str,
    d: Arc<download_hls::HlsDownloader>,
    token: CancellationToken,
) -> (Outcome, Snapshot) {
    if let Ok(storage) = shared.storage.lock() {
        if let Ok(Some(mut r)) = storage.get_download(job_id) {
            r.status = "downloading".to_string();
            r.updated_at = iso8601_now();
            let _ = storage.upsert_download(&r);
        }
    }
    let parts_dir = shared.parts_dir.clone();
    let (tx, rx) = mpsc::channel(256);
    let fwd = spawn_forwarder(Arc::clone(shared), job_id.to_string(), rx);
    // The engine's shared client: proxy settings apply to streams too (P7-4).
    let res = d
        .execute_with(&shared.http_client, job_id, &parts_dir, token, tx)
        .await;
    let last = fwd.await.unwrap_or_default();
    let outcome = match res {
        Ok(final_path) => {
            let final_size = std::fs::metadata(&final_path).map(|m| m.len()).unwrap_or(0);
            if let Ok(storage) = shared.storage.lock() {
                if let Ok(Some(mut r)) = storage.get_download(job_id) {
                    r.status = "complete".to_string();
                    r.final_path = Some(final_path.to_string_lossy().to_string());
                    r.total_bytes = Some(final_size);
                    r.error_code = None;
                    r.error_message = None;
                    r.completed_at = Some(iso8601_now());
                    r.updated_at = iso8601_now();
                    let _ = storage.upsert_download(&r);
                }
            }
            Outcome::Done
        }
        Err(download_hls::HlsError::Cancelled) => {
            if let Ok(storage) = shared.storage.lock() {
                if let Ok(Some(mut r)) = storage.get_download(job_id) {
                    r.status = "paused".to_string();
                    r.updated_at = iso8601_now();
                    let _ = storage.upsert_download(&r);
                }
            }
            Outcome::Cancelled
        }
        Err(download_hls::HlsError::PolicyBlocked(ref detail)) => {
            if let Ok(storage) = shared.storage.lock() {
                if let Ok(Some(mut r)) = storage.get_download(job_id) {
                    r.status = "error".to_string();
                    r.error_code = Some("POLICY_BLOCKED".to_string());
                    r.error_message = Some(detail.clone());
                    r.updated_at = iso8601_now();
                    let _ = storage.upsert_download(&r);
                }
            }
            Outcome::Failed("POLICY_BLOCKED".into(), detail.clone())
        }
        Err(e) => {
            if let Ok(storage) = shared.storage.lock() {
                if let Ok(Some(mut r)) = storage.get_download(job_id) {
                    r.status = "error".to_string();
                    r.error_code = Some("HLS_ERROR".to_string());
                    r.error_message = Some(e.to_string());
                    r.updated_at = iso8601_now();
                    let _ = storage.upsert_download(&r);
                }
            }
            Outcome::Failed("HLS_ERROR".into(), e.to_string())
        }
    };
    (outcome, last)
}

async fn run_dash(
    shared: &Arc<Shared>,
    job_id: &str,
    d: Arc<download_dash::DashDownloader>,
    token: CancellationToken,
) -> (Outcome, Snapshot) {
    if let Ok(storage) = shared.storage.lock() {
        if let Ok(Some(mut r)) = storage.get_download(job_id) {
            r.status = "downloading".to_string();
            r.updated_at = iso8601_now();
            let _ = storage.upsert_download(&r);
        }
    }
    let parts_dir = shared.parts_dir.clone();
    let (tx, mut rx) = mpsc::channel::<download_dash::DashProgress>(256);
    let shared_fwd = Arc::clone(shared);
    let jid = job_id.to_string();
    let fwd = tokio::spawn(async move {
        let mut last = Snapshot::default();
        while let Some(p) = rx.recv().await {
            let snap = Snapshot {
                total: p.total_bytes,
                downloaded: p.downloaded_bytes,
                percent: if p.total_bytes > 0 {
                    (p.downloaded_bytes as f64 / p.total_bytes as f64) * 100.0
                } else {
                    0.0
                },
                segments: Vec::new(),
                filename: None,
                final_path: None,
            };
            emit_status(&shared_fwd, &jid, &snap, DF_STATUS_DOWNLOADING, None);
            last = snap;
        }
        last
    });

    // The engine's shared client: proxy settings apply to streams too (P7-4).
    let res = d
        .execute_with(&shared.http_client, job_id, &parts_dir, token, tx)
        .await;
    let last = fwd.await.unwrap_or_default();
    let outcome = match res {
        Ok(final_path) => {
            let final_size = std::fs::metadata(&final_path).map(|m| m.len()).unwrap_or(0);
            if let Ok(storage) = shared.storage.lock() {
                if let Ok(Some(mut r)) = storage.get_download(job_id) {
                    r.status = "complete".to_string();
                    r.final_path = Some(final_path.to_string_lossy().to_string());
                    r.total_bytes = Some(final_size);
                    r.error_code = None;
                    r.error_message = None;
                    r.completed_at = Some(iso8601_now());
                    r.updated_at = iso8601_now();
                    let _ = storage.upsert_download(&r);
                }
            }
            // The UI learns about completion from this event (DASH never sent one: a finished
            // job stayed "downloading" in the window).
            let done = Snapshot {
                total: final_size,
                downloaded: final_size,
                percent: 100.0,
                segments: Vec::new(),
                filename: final_path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned()),
                final_path: Some(final_path.to_string_lossy().into_owned()),
            };
            emit_status(shared, job_id, &done, DF_STATUS_COMPLETE, None);
            Outcome::Done
        }
        Err(download_dash::DashError::Cancelled) => {
            if let Ok(storage) = shared.storage.lock() {
                if let Ok(Some(mut r)) = storage.get_download(job_id) {
                    r.status = "paused".to_string();
                    r.updated_at = iso8601_now();
                    let _ = storage.upsert_download(&r);
                }
            }
            Outcome::Cancelled
        }
        Err(download_dash::DashError::PolicyBlocked(ref detail)) => {
            if let Ok(storage) = shared.storage.lock() {
                if let Ok(Some(mut r)) = storage.get_download(job_id) {
                    r.status = "error".to_string();
                    r.error_code = Some("POLICY_BLOCKED".to_string());
                    r.error_message = Some(detail.clone());
                    r.updated_at = iso8601_now();
                    let _ = storage.upsert_download(&r);
                }
            }
            Outcome::Failed("POLICY_BLOCKED".into(), detail.clone())
        }
        Err(e) => {
            if let Ok(storage) = shared.storage.lock() {
                if let Ok(Some(mut r)) = storage.get_download(job_id) {
                    r.status = "error".to_string();
                    r.error_code = Some("DASH_ERROR".to_string());
                    r.error_message = Some(e.to_string());
                    r.updated_at = iso8601_now();
                    let _ = storage.upsert_download(&r);
                }
            }
            Outcome::Failed("DASH_ERROR".into(), e.to_string())
        }
    };
    (outcome, last)
}

// --- Exported C-ABI Functions ---

/// Returns the DownloadForge core library version.
#[no_mangle]
pub extern "C" fn df_version() -> *const c_char {
    ffi_guard!(std::ptr::null(), {
        static VERSION: &str = concat!(env!("CARGO_PKG_VERSION"), "\0");
        VERSION.as_ptr() as *const c_char
    })
}

/// Returns the C-ABI contract version (see `DF_ABI_VERSION` in downloadforge.h).
#[no_mangle]
pub extern "C" fn df_abi_version() -> u32 {
    ffi_guard!(0, { DF_ABI_VERSION })
}

/// Frees a string previously allocated by this library.
///
/// # Safety
/// `s` must be NULL or a pointer returned by this library that has not been freed yet.
#[no_mangle]
pub unsafe extern "C" fn df_string_free(s: *mut c_char) {
    ffi_guard!((), {
        if !s.is_null() {
            let _ = CString::from_raw(s);
        }
    })
}

/// Initializes a new DownloadForge engine instance and background async runtime.
/// Returns an opaque pointer handle, or NULL on error.
///
/// # Safety
/// `parts_dir` must be NULL or a valid NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn df_engine_create(parts_dir: *const c_char) -> DfEngineHandle {
    ffi_guard!(std::ptr::null_mut(), {
        let result = catch_unwind(|| {
            if parts_dir.is_null() {
                return std::ptr::null_mut();
            }
            let parts_path_str = match CStr::from_ptr(parts_dir).to_str() {
                Ok(s) => s,
                Err(_) => return std::ptr::null_mut(),
            };
            // The engine log: <data dir>/logs/downloadforge.log (data dir = parent of parts/).
            {
                let parts = std::path::Path::new(parts_path_str);
                download_core::init_logging(parts.parent().unwrap_or(parts));
            }
            let runtime = match Runtime::new() {
                Ok(rt) => rt,
                Err(_) => return std::ptr::null_mut(),
            };

            let parts_path = PathBuf::from(parts_path_str);
            let _ = std::fs::create_dir_all(&parts_path);
            download_core::init_logging(&parts_path);
            let db_path = parts_path.join("downloads.db");
            let mut storage_error: Option<String> = None;
            let storage = match Storage::open(&db_path) {
                Ok(s) => Arc::new(Mutex::new(s)),
                Err(e) => {
                    let err_msg = format!(
                        "Database cannot open {}: {e}; persistence disabled",
                        db_path.display()
                    );
                    tracing::error!("[DownloadForge Storage] {err_msg}");
                    storage_error = Some(err_msg);
                    match Storage::open(":memory:") {
                        Ok(s) => Arc::new(Mutex::new(s)),
                        Err(_) => return std::ptr::null_mut(),
                    }
                }
            };
            let store = match download_core::persist::JobStore::spawn(&db_path) {
                Ok(s) => Some(s),
                Err(e) => {
                    let err_msg = format!(
                        "ENGINE_DB cannot open {}: {e}; persistence disabled",
                        db_path.display()
                    );
                    tracing::error!("[DownloadForge Storage] {err_msg}");
                    if storage_error.is_none() {
                        storage_error = Some(err_msg);
                    }
                    None
                }
            };
            let mut engine = match DownloadEngine::new(&parts_path) {
                Ok(eng) => eng,
                Err(_) => return std::ptr::null_mut(),
            };
            if let Some(s) = store {
                engine = engine.with_store(s);
            }
            // P7-5: passwords live in the OS keyring. Move any left in the database there first;
            // a password is only removed from SQLite once the keyring has it.
            let secrets = download_storage::secrets::default_store();
            // Persisted settings take effect from the first job, not only after the next change.
            // Proxy password is loaded asynchronously in the background so slow keyrings never block startup (P10-0).
            match storage.lock().map(|st| st.get_typed_settings()) {
                Ok(Ok(settings)) => apply_settings(&engine, &settings, None),
                Err(_) => tracing::error!("[DownloadForge Storage] settings lock poisoned"),
                Ok(Err(e)) => {
                    tracing::error!("[DownloadForge Storage] loading settings failed: {e}")
                }
            }

            // Run recovery and populate Shared.jobs
            let recovered = runtime
                .block_on(async {
                    let r = engine.recover(&db_path).await;
                    // Recovery rewrites statuses (e.g. SABR -> SESSION_EXPIRED) through the store;
                    // they must be committed before the rows are read back below.
                    if let Some(store) = engine.store() {
                        store.flush().await;
                    }
                    r
                })
                .unwrap_or_else(|e| {
                    tracing::error!("[DownloadForge Storage] ENGINE_DB recovery failed: {e}");
                    Vec::new()
                });
            // Recovered request context per job: non-secret headers and, crucially, `public_only`
            // for browser-originated jobs. A re-probe after restart must keep the SSRF policy.
            let recovered_auth: HashMap<String, Option<RequestAuth>> = recovered
                .into_iter()
                .map(|r| (r.job.id, r.job.auth))
                .collect();
            let auth_of = |id: &str| recovered_auth.get(id).cloned().flatten();

            let all_db_rows = storage
                .lock()
                .ok()
                .and_then(|s| s.load_all().ok())
                .unwrap_or_default();
            let records_by_id: HashMap<String, (DownloadRecord, Vec<SegmentRecord>)> = all_db_rows
                .into_iter()
                .map(|(r, s)| (r.id.clone(), (r, s)))
                .collect();

            let mut initial_jobs = HashMap::new();
            for (id, (rec, _)) in &records_by_id {
                if rec.parent_id.is_some() {
                    continue;
                }
                let job_speed_limit = if rec.speed_limit > 0 {
                    Some(rec.speed_limit)
                } else {
                    None
                };
                let job_file_exists_policy =
                    rec.file_exists_policy.as_deref().and_then(|s| match s {
                        "rename" => Some(download_files::FileExistsPolicy::Rename),
                        "overwrite" => Some(download_files::FileExistsPolicy::Overwrite),
                        "ask" => Some(download_files::FileExistsPolicy::Ask),
                        _ => None,
                    });
                match rec.kind {
                    DownloadKind::Adaptive => {
                        let v_id = format!("{}-v", id);
                        let a_id = format!("{}-a", id);
                        let v_rec = records_by_id.get(&v_id).map(|(r, _)| r);
                        let a_rec = records_by_id.get(&a_id).map(|(r, _)| r);
                        if let (Some(vr), Some(ar)) = (v_rec, a_rec) {
                            let kind = JobKind::Adaptive {
                                video: PlainSpec {
                                    url: vr.url.clone(),
                                    filename: vr.filename.clone(),
                                    dir: PathBuf::from(&vr.directory),
                                    connections: vr.connections as usize,
                                    auth: auth_of(&v_id),
                                },
                                audio: PlainSpec {
                                    url: ar.url.clone(),
                                    filename: ar.filename.clone(),
                                    dir: PathBuf::from(&ar.directory),
                                    connections: ar.connections as usize,
                                    auth: auth_of(&a_id),
                                },
                                video_job_id: v_id,
                                audio_job_id: a_id,
                                output_dir: PathBuf::from(&rec.directory),
                                output_name: rec.filename.clone(),
                            };
                            let phase = match rec.status.as_str() {
                                "error" => Phase::Failed,
                                _ => Phase::Ready,
                            };
                            initial_jobs.insert(
                                id.clone(),
                                JobEntry {
                                    kind,
                                    phase,
                                    start_when_ready: false,
                                    speed_limit: job_speed_limit,
                                    file_exists_policy: job_file_exists_policy,
                                },
                            );
                        }
                    }
                    DownloadKind::Sabr => {
                        initial_jobs.insert(
                            id.clone(),
                            JobEntry {
                                kind: JobKind::Sabr(None),
                                phase: Phase::Failed,
                                start_when_ready: false,
                                speed_limit: job_speed_limit,
                                file_exists_policy: job_file_exists_policy,
                            },
                        );
                    }
                    DownloadKind::Ftp => {
                        let job = download_ftp::FtpJob {
                            url: rec.url.clone(),
                            dest_dir: PathBuf::from(&rec.directory),
                            filename: rec.filename.clone(),
                            connections: rec.connections.max(1) as usize,
                            site_login: None,
                            file_exists: download_files::FileExistsPolicy::Rename,
                        };
                        let phase = match rec.status.as_str() {
                            "error" => Phase::Failed,
                            _ => Phase::Ready,
                        };
                        initial_jobs.insert(
                            id.clone(),
                            JobEntry {
                                kind: JobKind::Ftp(job, rec.public_only),
                                phase,
                                start_when_ready: false,
                                speed_limit: job_speed_limit,
                                file_exists_policy: job_file_exists_policy,
                            },
                        );
                    }
                    DownloadKind::Hls => {
                        let headers: HashMap<String, String> =
                            serde_json::from_str(&rec.safe_headers_json).unwrap_or_default();
                        let downloader = Arc::new(download_hls::HlsDownloader::new(
                            rec.url.clone(),
                            PathBuf::from(&rec.directory),
                            rec.filename.clone(),
                            headers,
                            rec.public_only,
                            rec.connections as usize,
                        ));
                        let phase = match rec.status.as_str() {
                            "error" => Phase::Failed,
                            _ => Phase::Ready,
                        };
                        initial_jobs.insert(
                            id.clone(),
                            JobEntry {
                                kind: JobKind::Hls(Some(downloader)),
                                phase,
                                start_when_ready: false,
                                speed_limit: job_speed_limit,
                                file_exists_policy: job_file_exists_policy,
                            },
                        );
                    }
                    DownloadKind::Dash => {
                        let headers: HashMap<String, String> =
                            serde_json::from_str(&rec.safe_headers_json).unwrap_or_default();
                        let manifest_path = parts_path.join(format!("{}.mpd", rec.id));
                        let downloader = if manifest_path.exists() {
                            if let Ok(content) = std::fs::read_to_string(&manifest_path) {
                                Arc::new(download_dash::DashDownloader::with_manifest_content(
                                    content,
                                    rec.url.clone(),
                                    PathBuf::from(&rec.directory),
                                    rec.filename.clone(),
                                    headers,
                                    rec.connections as usize,
                                    rec.public_only,
                                ))
                            } else {
                                Arc::new(download_dash::DashDownloader::new(
                                    rec.url.clone(),
                                    PathBuf::from(&rec.directory),
                                    rec.filename.clone(),
                                    headers,
                                    rec.connections as usize,
                                    rec.public_only,
                                ))
                            }
                        } else {
                            Arc::new(download_dash::DashDownloader::new(
                                rec.url.clone(),
                                PathBuf::from(&rec.directory),
                                rec.filename.clone(),
                                headers,
                                rec.connections as usize,
                                rec.public_only,
                            ))
                        };
                        let phase = match rec.status.as_str() {
                            "error" => Phase::Failed,
                            _ => Phase::Ready,
                        };
                        initial_jobs.insert(
                            id.clone(),
                            JobEntry {
                                kind: JobKind::Dash(Some(downloader)),
                                phase,
                                start_when_ready: false,
                                speed_limit: job_speed_limit,
                                file_exists_policy: job_file_exists_policy,
                            },
                        );
                    }
                    DownloadKind::Plain if is_torrent_source(&rec.url) => {
                        let phase = match rec.status.as_str() {
                            "error" => Phase::Failed,
                            _ => Phase::Ready,
                        };
                        initial_jobs.insert(
                            id.clone(),
                            JobEntry {
                                kind: JobKind::Torrent {
                                    source: rec.url.clone(),
                                    dir: PathBuf::from(&rec.directory),
                                },
                                phase,
                                start_when_ready: false,
                                speed_limit: job_speed_limit,
                                file_exists_policy: job_file_exists_policy,
                            },
                        );
                    }
                    DownloadKind::Plain
                        if storage
                            .lock()
                            .ok()
                            .and_then(|s| s.resolved_source(id).ok().flatten())
                            .is_some_and(|page| page == rec.url) =>
                    {
                        // A resolver job that never got its media URLs: resolve again on start.
                        let auth = auth_of(id);
                        initial_jobs.insert(
                            id.clone(),
                            JobEntry {
                                kind: JobKind::Resolve(resolve_spec_of(
                                    Path::new(&rec.directory),
                                    &rec.filename,
                                    rec.connections.max(1) as usize,
                                    auth.as_ref(),
                                    storage
                                        .lock()
                                        .ok()
                                        .and_then(|s| s.resolved_format(id).ok().flatten()),
                                )),
                                phase: Phase::Failed,
                                start_when_ready: false,
                                speed_limit: job_speed_limit,
                                file_exists_policy: job_file_exists_policy,
                            },
                        );
                    }
                    DownloadKind::Plain => {
                        let auth = auth_of(id).or_else(|| {
                            if rec.public_only {
                                Some(RequestAuth {
                                    public_only: true,
                                    ..Default::default()
                                })
                            } else {
                                None
                            }
                        });
                        let spec = PlainSpec {
                            url: rec.url.clone(),
                            filename: rec.filename.clone(),
                            dir: PathBuf::from(&rec.directory),
                            connections: rec.connections as usize,
                            auth,
                        };
                        let phase = match rec.status.as_str() {
                            "error" => Phase::Failed,
                            _ => Phase::Ready,
                        };
                        initial_jobs.insert(
                            id.clone(),
                            JobEntry {
                                kind: JobKind::Plain(spec),
                                phase,
                                start_when_ready: false,
                                speed_limit: job_speed_limit,
                                file_exists_policy: job_file_exists_policy,
                            },
                        );
                    }
                }
            }

            // One set of HTTP clients for the engine and the FFI, so a proxy change reaches both.
            let http_client = engine.http_client();
            // P7-5: Site Manager logins answer a server's 401 (Basic, Digest, NTLM) for every HTTP
            // download, restored ones included. The password comes from the keyring at that moment.
            {
                let (storage, secrets) = (Arc::clone(&storage), Arc::clone(&secrets));
                http_client.set_credential_provider(Some(Arc::new(move |host: &str| {
                    let cred = storage.lock().ok()?.find_credential_for_host(host).ok()??;
                    let cred = with_secret_password(secrets.as_ref(), cred);
                    Some(download_http::ResolvedSiteLogin {
                        username: cred.username,
                        password: cred.password,
                        allow_unencrypted_http: cred.allow_unencrypted_http,
                    })
                })));
            }

            let scheduler = QueueScheduler::new();
            let mut were_running: Vec<String> = Vec::new();
            if let Ok(st) = storage.lock() {
                if let Ok(saved_queues) = st.load_queues() {
                    for q in saved_queues {
                        if q.is_running {
                            were_running.push(q.name.clone());
                        }
                        scheduler.create_or_update_queue(&q.name, q.max_simultaneous as usize);
                        let schedule_type = match q.schedule_type {
                            1 => download_core::scheduler::ScheduleType::Once,
                            2 => download_core::scheduler::ScheduleType::Daily,
                            3 => download_core::scheduler::ScheduleType::Weekly,
                            _ => download_core::scheduler::ScheduleType::Manual,
                        };
                        let power_action = PowerAction::from_u32(q.power_action as u32);
                        let config = download_core::scheduler::QueueScheduleConfig {
                            schedule_type,
                            start_time_secs: q.start_time_secs,
                            stop_time_secs: q.stop_time_secs,
                            days_mask: q.days_mask as u8,
                            max_simultaneous: (q.max_simultaneous as usize).max(1),
                            retry_count_on_failure: q.retry_count,
                            power_action,
                            is_sync: q.is_sync,
                            sync_interval_secs: q.sync_interval_secs,
                        };
                        scheduler.configure_full_schedule(&q.name, config);
                    }
                }
                // The built-in queues need rows too: queue_items references queues(name).
                let saved: Vec<String> = st
                    .load_queues()
                    .map(|v| v.into_iter().map(|q| q.name).collect())
                    .unwrap_or_default();
                for builtin in ["Main download queue", "Synchronization queue"] {
                    if !saved.iter().any(|n| n == builtin) {
                        let _ = st.save_queue(&download_storage::QueueRecord {
                            name: builtin.to_string(),
                            schedule_type: 0,
                            start_time_secs: None,
                            stop_time_secs: None,
                            days_mask: 127,
                            max_simultaneous: 1,
                            retry_count: 0,
                            power_action: 0,
                            is_sync: builtin == "Synchronization queue",
                            sync_interval_secs: 300,
                            is_running: false,
                        });
                    }
                }
                // Membership: waiting jobs in their saved order; finished ones as completed (what a
                // synchronization queue checks). A finished job is never queued to run again.
                let records = st.load_all().unwrap_or_default();
                let status_of = |id: &str| {
                    records
                        .iter()
                        .find(|(r, _)| r.id == id)
                        .map(|(r, _)| r.status.clone())
                };
                for q in scheduler.list_queues() {
                    for job_id in st.load_queue_items(&q.name).unwrap_or_default() {
                        match status_of(&job_id).as_deref() {
                            Some("complete") => {
                                scheduler.add_completed(&q.name, &job_id);
                            }
                            Some(_) => {
                                scheduler.add_to_queue(&q.name, &job_id);
                            }
                            None => {}
                        }
                    }
                }
                for (r, _) in &records {
                    if let Some(qn) = r.queue_name.as_deref() {
                        if r.status == "complete" {
                            scheduler.add_completed(qn, &r.id);
                        }
                    }
                }
            }

            let conversions = load_conversions(&storage);
            let shared = Arc::new(Shared {
                engine,
                http_client,
                scheduler,
                storage,
                storage_error: Mutex::new(storage_error),
                parts_dir: parts_path.clone(),
                secrets: Arc::clone(&secrets),
                cached_proxy_password: Mutex::new(None),
                cached_has_proxy_password: std::sync::atomic::AtomicI32::new(0),
                proxy_pw_gen: std::sync::atomic::AtomicU64::new(0),
                proxy_pw_write: Mutex::new(()),
                conversions: Mutex::new(conversions),
                #[cfg(feature = "torrent")]
                torrent: tokio::sync::OnceCell::new(),
                active_jobs: Mutex::new(HashMap::new()),
                jobs: Mutex::new(initial_jobs),
                callback: Mutex::new(None),
                settings_callback: Mutex::new(None),
                queue_finished_callback: Mutex::new(None),
                mock_power: Arc::new(download_core::power::MockPowerExecutor::new()),
                use_mock_power: std::sync::atomic::AtomicBool::new(false),
            });

            // Background load of keyring secrets (proxy password and site credential migration, P10-0)
            let bg_shared = Arc::clone(&shared);
            runtime.spawn_blocking(move || {
                if let Ok(st) = bg_shared.storage.lock() {
                    migrate_site_passwords(&st, bg_shared.secrets.as_ref());
                }
                let loaded_pw = bg_shared
                    .secrets
                    .get(download_storage::secrets::PROXY_KEY)
                    .unwrap_or(None);
                let _lock = safe_lock(&bg_shared.proxy_pw_write);
                if bg_shared.proxy_pw_gen.load(Ordering::SeqCst) == 0 {
                    let has = if loaded_pw.as_ref().is_some_and(|p| !p.is_empty()) {
                        1
                    } else {
                        0
                    };
                    *safe_lock(&bg_shared.cached_proxy_password) = loaded_pw.clone();
                    bg_shared
                        .cached_has_proxy_password
                        .store(has, Ordering::SeqCst);
                    if let Ok(st) = bg_shared.storage.lock() {
                        if let Ok(settings) = st.get_typed_settings() {
                            apply_settings(&bg_shared.engine, &settings, loaded_pw.as_deref());
                        }
                    }
                }
            });

            // Queues that were running when the app stopped (or crashed) continue where they were.
            for name in &were_running {
                let jobs = shared.scheduler.start_queue(name);
                start_queued(&shared, runtime.handle(), name, jobs);
            }

            // 1-second background queue scheduler tick task (P5-2)
            let tick_shared = Arc::clone(&shared);
            let tick_rt = runtime.handle().clone();
            runtime.spawn(async move {
                let mut interval = tokio::time::interval(std::time::Duration::from_secs(1));
                interval.tick().await; // Initial tick fires immediately, consume it
                let mut saved_running: HashMap<String, bool> = HashMap::new();
                loop {
                    interval.tick().await;
                    let events = tick_shared.scheduler.tick();
                    for q in tick_shared.scheduler.list_queues() {
                        if saved_running.insert(q.name.clone(), q.is_running) != Some(q.is_running)
                        {
                            persist_queue_config(&tick_shared, &q.name);
                        }
                    }
                    for ev in events {
                        // Stop time reached: pause what was running (it waits at the queue's front).
                        pause_jobs(&tick_shared, &ev.stopped_jobs);
                        start_queued(&tick_shared, &tick_rt, &ev.queue_name, ev.started_jobs);
                    }
                    // P5-5: periodic synchronization checks, off the tick so a slow server never
                    // delays scheduling.
                    for queue in tick_shared.scheduler.sync_queues_due() {
                        tokio::spawn(sync_check_queue(
                            Arc::clone(&tick_shared),
                            tick_rt.clone(),
                            queue,
                        ));
                    }
                }
            });

            let ctx = Box::new(EngineContext { runtime, shared });
            Box::into_raw(ctx) as DfEngineHandle
        });
        result.unwrap_or(std::ptr::null_mut())
    })
}

/// Destroys a DownloadForge engine instance and cancels any running downloads.
///
/// # Safety
/// `handle` must be NULL or a handle from `df_engine_create` that has not been destroyed yet.
#[no_mangle]
pub unsafe extern "C" fn df_engine_destroy(handle: DfEngineHandle) {
    ffi_guard!((), {
        if handle.is_null() {
            return;
        }
        let _ = catch_unwind(|| {
            let ctx = Box::from_raw(handle as *mut EngineContext);
            // Silence callbacks first: the host may be tearing down the object behind user_data.
            if let Ok(mut cb) = ctx.callback.lock() {
                *cb = None;
            }
            if let Ok(mut qcb) = ctx.queue_finished_callback.lock() {
                *qcb = None;
            }
            if let Ok(jobs) = ctx.active_jobs.lock() {
                for job in jobs.values() {
                    job.cancel_token.cancel();
                }
            }
            if let Some(store) = ctx.engine.store() {
                ctx.runtime.block_on(async { store.flush().await });
            }
            let EngineContext { runtime, shared } = *ctx;
            runtime.shutdown_timeout(std::time::Duration::from_secs(2));
            drop(shared);
        });
    })
}

/// Returns whether the engine encountered a persistent storage initialization failure.
///
/// If a storage error occurred, writes the error message to `out_buf` (up to `out_size` bytes,
/// NUL-terminated) and returns 1. If storage initialized cleanly, returns 0.
///
/// # Safety
/// `handle` must be a live engine handle. `out_buf` must be NULL or point to at least `out_size` writable bytes.
#[no_mangle]
pub unsafe extern "C" fn df_engine_storage_error(
    handle: DfEngineHandle,
    out_buf: *mut c_char,
    out_size: u32,
) -> c_int {
    ffi_guard!(DF_ERR_PANIC, {
        if handle.is_null() {
            return DF_ERR_NULL_PTR;
        }
        let ctx = &*(handle as *const EngineContext);
        let guard = match ctx.storage_error.lock() {
            Ok(g) => g,
            Err(_) => return DF_ERR_ENGINE,
        };
        match guard.as_deref() {
            Some(msg) => {
                write_c_string(msg, out_buf, out_size);
                1
            }
            None => {
                if !out_buf.is_null() && out_size > 0 {
                    *out_buf = 0;
                }
                0
            }
        }
    })
}

/// Resolves a standardized error code string to its user-friendly catalogue message.
///
/// # Safety
/// `code` must be NULL or a valid NUL-terminated C string.
#[no_mangle]
pub unsafe extern "C" fn df_error_catalog_message(code: *const c_char) -> *const c_char {
    ffi_guard!(std::ptr::null(), {
        if code.is_null() {
            return std::ptr::null();
        }
        let c_str = CStr::from_ptr(code);
        let Ok(code_str) = c_str.to_str() else {
            return std::ptr::null();
        };
        // One NUL-terminated copy of each download-api message, built once and kept for the
        // process lifetime so the returned pointer stays valid (download-api is the only source).
        static MESSAGES: std::sync::OnceLock<HashMap<download_api::ErrorCode, CString>> =
            std::sync::OnceLock::new();
        let table = MESSAGES.get_or_init(|| {
            download_api::ErrorCode::ALL
                .iter()
                .map(|c| {
                    let m = CString::new(c.user_facing_message()).unwrap_or_default();
                    (*c, m)
                })
                .collect()
        });
        download_api::ErrorCode::from_code_str(code_str)
            .and_then(|c| table.get(&c))
            .map_or(std::ptr::null(), |m| m.as_ptr())
    })
}

/// Registers a progress callback for real-time progress events and segment visualization.
///
/// # Safety
/// `handle` must be a live engine handle. `user_data` must stay valid until the callback is
/// replaced or the engine is destroyed; the callback is invoked from engine threads.
#[no_mangle]
pub unsafe extern "C" fn df_set_progress_callback(
    handle: DfEngineHandle,
    callback: Option<DfProgressCallback>,
    user_data: *mut c_void,
) -> c_int {
    ffi_guard!(DF_ERR_PANIC, {
        if handle.is_null() {
            return DF_ERR_NULL_PTR;
        }
        let ctx = &*(handle as *const EngineContext);
        let mut cb_guard = match ctx.callback.lock() {
            Ok(g) => g,
            Err(_) => return DF_ERR_ENGINE,
        };
        *cb_guard = callback.map(|cb| (cb, user_data as usize));
        DF_OK
    })
}

/// Probes a remote URL for Range support, Content-Length, and validators.
///
/// **Blocking:** performs network I/O on the calling thread (up to ~80 s). Never call it from a
/// UI thread; `df_download_add*` probe asynchronously instead.
///
/// # Safety
/// `handle` must be a live engine handle, `url` a valid NUL-terminated string and `out_result`
/// a valid writable pointer. Free the result with `df_probe_result_free`.
#[no_mangle]
pub unsafe extern "C" fn df_probe_url(
    handle: DfEngineHandle,
    url: *const c_char,
    out_result: *mut DfProbeResult,
) -> c_int {
    ffi_guard!(DF_ERR_PANIC, {
        if handle.is_null() || url.is_null() || out_result.is_null() {
            return DF_ERR_NULL_PTR;
        }
        let url_str = match CStr::from_ptr(url).to_str() {
            Ok(s) => s,
            Err(_) => return DF_ERR_INVALID_UTF8,
        };
        let ctx = &*(handle as *const EngineContext);
        let probe_res = ctx
            .runtime
            .block_on(async { ctx.http_client.probe(url_str).await });

        match probe_res {
            Ok(info) => {
                (*out_result).success = 1;
                (*out_result).total_bytes = info.total_bytes.unwrap_or(0);
                (*out_result).ranges_supported = info.ranges as c_int;
                (*out_result).validator = match info.validator {
                    Some(v) => CString::new(v)
                        .map(|cs| cs.into_raw())
                        .unwrap_or(std::ptr::null_mut()),
                    None => std::ptr::null_mut(),
                };
                (*out_result).error_message = std::ptr::null_mut();
            }
            Err(e) => {
                (*out_result).success = 0;
                (*out_result).total_bytes = 0;
                (*out_result).ranges_supported = 0;
                (*out_result).validator = std::ptr::null_mut();
                (*out_result).error_message = CString::new(e.to_string())
                    .map(|cs| cs.into_raw())
                    .unwrap_or(std::ptr::null_mut());
            }
        }
        DF_OK
    })
}

/// Frees memory allocated within a DfProbeResult.
///
/// # Safety
/// `result` must be NULL or point to a `DfProbeResult` filled by `df_probe_url`.
#[no_mangle]
pub unsafe extern "C" fn df_probe_result_free(result: *mut DfProbeResult) {
    ffi_guard!((), {
        if !result.is_null() {
            if !(*result).validator.is_null() {
                let _ = CString::from_raw((*result).validator);
                (*result).validator = std::ptr::null_mut();
            }
            if !(*result).error_message.is_null() {
                let _ = CString::from_raw((*result).error_message);
                (*result).error_message = std::ptr::null_mut();
            }
        }
    })
}

fn parse_auth_from_headers_json(url: &str, headers_json: *const c_char) -> Option<RequestAuth> {
    let mut custom_headers = HashMap::new();

    if !headers_json.is_null() {
        if let Ok(json_str) = unsafe { CStr::from_ptr(headers_json).to_str() } {
            if let Ok(serde_json::Value::Object(map)) =
                serde_json::from_str::<serde_json::Value>(json_str)
            {
                for (k, v) in map {
                    // Never forward transport, range or encoding headers: the engine owns them.
                    if is_blocked_forward_header(&k) {
                        continue;
                    }
                    if let Some(s) = v.as_str() {
                        if !s.is_empty() {
                            custom_headers.insert(k, s.to_string());
                        }
                    }
                }
            }
        }
    }

    // Platform-specific headers for video streaming CDNs
    let url_lower = url.to_lowercase();
    let is_tiktok = url_lower.contains("tiktok.com")
        || url_lower.contains("tiktokcdn.com")
        || url_lower.contains("byteoversea.com")
        || url_lower.contains("ibytedtos.com");
    let is_instagram = url_lower.contains("cdninstagram.com")
        || url_lower.contains("fbcdn.net")
        || url_lower.contains("instagram.com");

    let mut set_default = |name: &str, value: &str| {
        if !custom_headers.keys().any(|k| k.eq_ignore_ascii_case(name)) {
            custom_headers.insert(name.to_string(), value.to_string());
        }
    };
    if is_tiktok {
        set_default("Referer", "https://www.tiktok.com/");
        set_default("Origin", "https://www.tiktok.com");
        set_default("Sec-Fetch-Dest", "video");
        set_default("Sec-Fetch-Mode", "no-cors");
        set_default("Sec-Fetch-Site", "cross-site");
        set_default("Accept", "*/*");
    } else if is_instagram {
        set_default("Referer", "https://www.instagram.com/");
        set_default("Origin", "https://www.instagram.com");
        set_default("Sec-Fetch-Dest", "video");
        set_default("Sec-Fetch-Mode", "no-cors");
        set_default("Sec-Fetch-Site", "cross-site");
    }
    set_default(
        "User-Agent",
        "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36",
    );

    // Jobs that arrive with browser context (headers JSON) originate from a web page and must not
    // reach the local network; manual adds (NULL headers) may.
    Some(RequestAuth {
        username: None,
        password: None,
        custom_headers,
        public_only: !headers_json.is_null(),
        allow_unencrypted_basic: false,
    })
}

unsafe fn opt_str<'a>(p: *const c_char) -> Result<Option<&'a str>, c_int> {
    if p.is_null() {
        Ok(None)
    } else {
        CStr::from_ptr(p)
            .to_str()
            .map(Some)
            .map_err(|_| DF_ERR_INVALID_UTF8)
    }
}

unsafe fn req_str<'a>(p: *const c_char) -> Result<&'a str, c_int> {
    opt_str(p)?.ok_or(DF_ERR_NULL_PTR)
}

unsafe fn write_c_string(s: &str, out: *mut c_char, size: u32) {
    if !out.is_null() && size > 0 {
        let bytes = s.as_bytes();
        let n = bytes.len().min((size - 1) as usize);
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), out as *mut u8, n);
        *out.add(n) = 0;
    }
}

unsafe fn write_job_id(id: &str, out: *mut c_char, size: u32) {
    write_c_string(id, out, size);
}

fn is_hls_url(url: &str) -> bool {
    url.split(['?', '#'])
        .next()
        .unwrap_or(url)
        .to_ascii_lowercase()
        .ends_with(".m3u8")
}

fn media_filename(name: &str, url: &str) -> String {
    let mut clean = if name.trim().is_empty() {
        let derived = url.split(['?', '#']).next().unwrap_or(url);
        download_files::sanitize_filename(derived.rsplit('/').next().unwrap_or("download"))
    } else {
        download_files::sanitize_filename(name)
    };
    if clean.to_lowercase().ends_with(".m3u8") {
        let base = &clean[..clean.len() - 5];
        clean = format!("{}.mp4", if base.is_empty() { "video" } else { base });
    }
    if !clean.contains('.') {
        clean = format!("{}.mp4", clean);
    }
    clean
}

fn register(ctx: &EngineContext, id: &str, kind: JobKind, phase: Phase) {
    safe_lock(&ctx.jobs).insert(
        id.to_string(),
        JobEntry {
            kind,
            phase,
            start_when_ready: false,
            speed_limit: None,
            file_exists_policy: None,
        },
    );
}

/// Adds a new download job with custom HTTP request headers (JSON object of name → value).
/// Returns immediately with the job id; the URL is probed in the background (status PROBING,
/// then QUEUED or ERROR). Call `df_download_start` at any time to start it once ready.
///
/// # Safety
/// `handle` must be a live engine handle; string arguments must be NULL or NUL-terminated;
/// `out_job_id` must be NULL or point to at least `out_job_id_size` writable bytes.
#[no_mangle]
pub unsafe extern "C" fn df_download_add_with_headers(
    handle: DfEngineHandle,
    url: *const c_char,
    filename: *const c_char,
    destination_dir: *const c_char,
    connections: u32,
    headers_json: *const c_char,
    out_job_id: *mut c_char,
    out_job_id_size: u32,
) -> c_int {
    ffi_guard!(DF_ERR_PANIC, {
        if handle.is_null() || url.is_null() || destination_dir.is_null() {
            return DF_ERR_NULL_PTR;
        }
        let (url_str, filename_str, dest_dir_str) =
            match (req_str(url), opt_str(filename), req_str(destination_dir)) {
                (Ok(u), Ok(f), Ok(d)) => (u, f.unwrap_or(""), d),
                _ => return DF_ERR_INVALID_UTF8,
            };
        let ctx = &*(handle as *const EngineContext);

        // P7-10: magnet links are torrents, added by the user only (never from a web page).
        if url_str.trim_start().starts_with("magnet:") {
            if !headers_json.is_null() {
                return DF_ERR_ENGINE;
            }
            return match add_torrent(ctx, url_str.trim(), dest_dir_str) {
                Ok(id) => {
                    write_job_id(&id, out_job_id, out_job_id_size);
                    DF_OK
                }
                Err(rc) => rc,
            };
        }

        // P7-3: FTP/FTPS URLs go to the FTP downloader; a browser origin (headers given) keeps
        // public_only as for HTTP (A5.15).
        if is_ftp_url(url_str) {
            return match add_ftp(
                ctx,
                url_str,
                filename_str,
                dest_dir_str,
                connections,
                !headers_json.is_null(),
            ) {
                Ok(id) => {
                    write_job_id(&id, out_job_id, out_job_id_size);
                    DF_OK
                }
                Err(rc) => rc,
            };
        }

        // P3-4 & P4-2: If same URL is already actively downloading or preparing, return its existing ID
        // ... but only a job with the same public_only policy (A5.15): a page's request must not
        // come back as a hand-added job, nor a hand-added one as a page's public-only job (the
        // cause of the redownload_keeps_the_public_only_policy flake, Phase 12F review).
        {
            let public_only = !headers_json.is_null();
            let active = safe_lock(&ctx.active_jobs);
            let jobs = safe_lock(&ctx.jobs);
            for (id, entry) in jobs.iter() {
                let is_active = active.contains_key(id) || entry.start_when_ready;
                if is_active {
                    let policy_of =
                        |a: &Option<RequestAuth>| a.as_ref().is_some_and(|a| a.public_only);
                    let matches_url = match &entry.kind {
                        JobKind::Plain(s) => s.url == url_str && policy_of(&s.auth) == public_only,
                        JobKind::Adaptive { video, .. } => {
                            video.url == url_str && policy_of(&video.auth) == public_only
                        }
                        _ => false,
                    };
                    if matches_url {
                        write_job_id(id, out_job_id, out_job_id_size);
                        return DF_OK;
                    }
                }
            }
        }

        let job_id = Uuid::new_v4().to_string();
        let spec = PlainSpec {
            url: url_str.to_string(),
            // No name given: leave it empty so the engine resolves it from Content-Disposition,
            // the final URL or the MIME type (P3-3). HLS playlists keep their `.mp4` naming.
            filename: if is_hls_url(url_str) {
                media_filename(filename_str, url_str)
            } else if filename_str.trim().is_empty() {
                String::new()
            } else {
                download_files::sanitize_filename(filename_str)
            },
            dir: PathBuf::from(dest_dir_str),
            connections: connections.max(1) as usize,
            auth: parse_auth_from_headers_json(url_str, headers_json),
        };
        register(ctx, &job_id, JobKind::Plain(spec), Phase::Preparing);
        spawn_prepare(
            Arc::clone(&ctx.shared),
            ctx.runtime.handle(),
            job_id.clone(),
        );
        write_job_id(&job_id, out_job_id, out_job_id_size);
        DF_OK
    })
}

/// Adds a fresh copy of an existing plain job (same URL, folder, requested name, connections and
/// request context) and returns the new id; the new job is probed and must be started with
/// `df_download_start`. The copy keeps the original's `public_only` policy (A5.15), so
/// "Redownload" of a browser download stays restricted to public destinations.
///
/// # Safety
/// Pointer arguments must be valid; `out_job_id` must hold `out_job_id_size` bytes.
#[no_mangle]
pub unsafe extern "C" fn df_download_redownload(
    handle: DfEngineHandle,
    job_id: *const c_char,
    out_job_id: *mut c_char,
    out_job_id_size: u32,
) -> c_int {
    ffi_guard!(DF_ERR_PANIC, {
        if handle.is_null() || job_id.is_null() || out_job_id.is_null() {
            return DF_ERR_NULL_PTR;
        }
        let id_str = match req_str(job_id) {
            Ok(s) => s,
            Err(e) => return e,
        };
        let ctx = &*(handle as *const EngineContext);
        let spec = match ctx.jobs.lock() {
            Ok(jobs) => match jobs.get(id_str).map(|e| &e.kind) {
                Some(JobKind::Plain(s)) => s.clone(),
                Some(_) => return DF_ERR_ENGINE,
                None => return DF_ERR_NOT_FOUND,
            },
            Err(_) => return DF_ERR_ENGINE,
        };
        let new_id = Uuid::new_v4().to_string();
        register(ctx, &new_id, JobKind::Plain(spec), Phase::Preparing);
        spawn_prepare(
            Arc::clone(&ctx.shared),
            ctx.runtime.handle(),
            new_id.clone(),
        );
        write_job_id(&new_id, out_job_id, out_job_id_size);
        DF_OK
    })
}

/// Adds a new download job to the engine. See `df_download_add_with_headers`.
///
/// # Safety
/// Same as `df_download_add_with_headers`.
#[no_mangle]
pub unsafe extern "C" fn df_download_add(
    handle: DfEngineHandle,
    url: *const c_char,
    filename: *const c_char,
    destination_dir: *const c_char,
    connections: u32,
    out_job_id: *mut c_char,
    out_job_id_size: u32,
) -> c_int {
    ffi_guard!(DF_ERR_PANIC, {
        df_download_add_with_headers(
            handle,
            url,
            filename,
            destination_dir,
            connections,
            std::ptr::null(),
            out_job_id,
            out_job_id_size,
        )
    })
}

/// Adds an adaptive video + audio job (two tracks downloaded in parallel, then muxed losslessly).
/// Returns immediately; both URLs are probed in the background.
///
/// # Safety
/// Same as `df_download_add_with_headers`.
#[no_mangle]
pub unsafe extern "C" fn df_download_add_adaptive_with_headers(
    handle: DfEngineHandle,
    video_url: *const c_char,
    audio_url: *const c_char,
    filename: *const c_char,
    destination_dir: *const c_char,
    connections: u32,
    headers_json: *const c_char,
    out_job_id: *mut c_char,
    out_job_id_size: u32,
) -> c_int {
    ffi_guard!(DF_ERR_PANIC, {
        if handle.is_null()
            || video_url.is_null()
            || audio_url.is_null()
            || destination_dir.is_null()
        {
            return DF_ERR_NULL_PTR;
        }
        let (v_url, a_url, fname, dest) = match (
            req_str(video_url),
            req_str(audio_url),
            opt_str(filename),
            req_str(destination_dir),
        ) {
            (Ok(v), Ok(a), Ok(f), Ok(d)) => (v, a, f.unwrap_or("video.mp4"), d),
            _ => return DF_ERR_INVALID_UTF8,
        };
        let ctx = &*(handle as *const EngineContext);
        let job_id = Uuid::new_v4().to_string();
        let clean_name = media_filename(fname, v_url);
        let dir = PathBuf::from(dest);
        let conns = connections.max(1) as usize;
        let track = |url: &str, suffix: &str| PlainSpec {
            url: url.to_string(),
            filename: format!("{}.{}.part", clean_name, suffix),
            dir: dir.clone(),
            connections: conns,
            auth: parse_auth_from_headers_json(url, headers_json),
        };
        let kind = JobKind::Adaptive {
            video: track(v_url, "video"),
            audio: track(a_url, "audio"),
            video_job_id: format!("{}-v", job_id),
            audio_job_id: format!("{}-a", job_id),
            output_dir: dir.clone(),
            output_name: clean_name.clone(),
        };
        let parent_rec = download_storage::DownloadRecord {
            id: job_id.clone(),
            kind: download_storage::DownloadKind::Adaptive,
            parent_id: None,
            url: format!("{} | {}", v_url, a_url),
            filename: clean_name.clone(),
            directory: dir.to_string_lossy().to_string(),
            category: "Video".to_string(),
            connections: conns as u32,
            total_bytes: None,
            status: "probing".to_string(),
            validator: None,
            ranges: true,
            // Referer/User-Agent (never cookies): the desktop's browser refresh opens this page (O-3).
            safe_headers_json: extract_safe_headers_and_public_only(
                parse_auth_from_headers_json(v_url, headers_json).as_ref(),
            )
            .0,
            // Browser jobs (headers given) are public_only like their tracks; refresh reads this (A5.15).
            public_only: !headers_json.is_null(),
            error_code: None,
            error_message: None,
            final_path: None,
            created_at: iso8601_now(),
            updated_at: iso8601_now(),
            completed_at: None,
            speed_limit: 0,
            file_exists_policy: None,
            queue_name: None,
        };
        if let Ok(storage) = ctx.storage.lock() {
            let _ = storage.upsert_download(&parent_rec);
        }
        register(ctx, &job_id, kind, Phase::Preparing);
        spawn_prepare(
            Arc::clone(&ctx.shared),
            ctx.runtime.handle(),
            job_id.clone(),
        );
        write_job_id(&job_id, out_job_id, out_job_id_size);
        DF_OK
    })
}

/// Adds an adaptive video + audio download job to the engine.
///
/// # Safety
/// Same as `df_download_add_with_headers`.
#[no_mangle]
pub unsafe extern "C" fn df_download_add_adaptive(
    handle: DfEngineHandle,
    video_url: *const c_char,
    audio_url: *const c_char,
    filename: *const c_char,
    destination_dir: *const c_char,
    connections: u32,
    out_job_id: *mut c_char,
    out_job_id_size: u32,
) -> c_int {
    ffi_guard!(DF_ERR_PANIC, {
        df_download_add_adaptive_with_headers(
            handle,
            video_url,
            audio_url,
            filename,
            destination_dir,
            connections,
            std::ptr::null(),
            out_job_id,
            out_job_id_size,
        )
    })
}

/// Adds a native HLS streaming download job to the engine.
///
/// # Safety
/// Same as `df_download_add_with_headers`.
#[no_mangle]
pub unsafe extern "C" fn df_download_add_hls(
    handle: DfEngineHandle,
    playlist_url: *const c_char,
    filename: *const c_char,
    destination_dir: *const c_char,
    connections: u32,
    headers_json: *const c_char,
    out_job_id: *mut c_char,
    out_job_id_size: u32,
) -> c_int {
    ffi_guard!(DF_ERR_PANIC, {
        if handle.is_null() || playlist_url.is_null() || destination_dir.is_null() {
            return DF_ERR_NULL_PTR;
        }
        let (url_str, fname, dest) = match (
            req_str(playlist_url),
            opt_str(filename),
            req_str(destination_dir),
        ) {
            (Ok(u), Ok(f), Ok(d)) => (u, f.unwrap_or("").to_string(), d),
            _ => return DF_ERR_INVALID_UTF8,
        };

        let headers_opt = opt_str(headers_json).ok().flatten();
        let is_browser = headers_opt.is_some();
        let (headers, safe_headers_json) = if let Some(raw) = headers_opt {
            match serde_json::from_str::<HashMap<String, String>>(raw) {
                Ok(h) => {
                    let filtered: HashMap<String, String> = h
                        .into_iter()
                        .filter(|(k, _)| !is_blocked_forward_header(k))
                        .collect();
                    let json = serde_json::to_string(&filtered).unwrap_or_default();
                    (filtered, json)
                }
                Err(_) => return DF_ERR_INVALID_UTF8,
            }
        } else {
            (HashMap::new(), String::new())
        };

        let ctx = &*(handle as *const EngineContext);
        let job_id = Uuid::new_v4().to_string();
        let clean_fname = media_filename(&fname, url_str);

        let hls_rec = download_storage::DownloadRecord {
            id: job_id.clone(),
            kind: download_storage::DownloadKind::Hls,
            parent_id: None,
            url: url_str.to_string(),
            filename: clean_fname.clone(),
            directory: dest.to_string(),
            category: "Video".to_string(),
            connections: connections.clamp(1, 16),
            total_bytes: None,
            status: "queued".to_string(),
            validator: None,
            ranges: true,
            safe_headers_json,
            public_only: is_browser,
            error_code: None,
            error_message: None,
            final_path: None,
            created_at: iso8601_now(),
            updated_at: iso8601_now(),
            completed_at: None,
            speed_limit: 0,
            file_exists_policy: None,
            queue_name: None,
        };
        if let Ok(storage) = ctx.storage.lock() {
            if let Err(e) = storage.upsert_download(&hls_rec) {
                tracing::warn!("[download-ffi] Failed to upsert HLS record: {:?}", e);
            }
        }

        let downloader = Arc::new(download_hls::HlsDownloader::new(
            url_str.to_string(),
            PathBuf::from(dest),
            clean_fname,
            headers,
            is_browser,
            connections as usize,
        ));

        register(ctx, &job_id, JobKind::Hls(Some(downloader)), Phase::Ready);
        write_job_id(&job_id, out_job_id, out_job_id_size);
        DF_OK
    })
}

/// Adds a native MPEG-DASH stream download job to the engine queue.
///
/// # Safety
/// Pointer arguments must be valid.
#[no_mangle]
pub unsafe extern "C" fn df_download_add_dash(
    handle: DfEngineHandle,
    mpd_url: *const c_char,
    filename: *const c_char,
    destination_dir: *const c_char,
    connections: u32,
    headers_json: *const c_char,
    out_job_id: *mut c_char,
    out_job_id_size: u32,
) -> c_int {
    ffi_guard!(DF_ERR_PANIC, {
        if handle.is_null() || mpd_url.is_null() || destination_dir.is_null() {
            return DF_ERR_NULL_PTR;
        }
        let (url_str, fname, dest) = match (
            req_str(mpd_url),
            opt_str(filename),
            req_str(destination_dir),
        ) {
            (Ok(u), Ok(f), Ok(d)) => (u, f.unwrap_or("").to_string(), d),
            (Err(e), _, _) | (_, Err(e), _) | (_, _, Err(e)) => return e,
        };

        let headers_opt = opt_str(headers_json).ok().flatten();
        let is_browser = headers_opt.is_some();
        let (headers, safe_headers_json) = if let Some(raw) = headers_opt {
            match serde_json::from_str::<HashMap<String, String>>(raw) {
                Ok(h) => {
                    let filtered: HashMap<String, String> = h
                        .into_iter()
                        .filter(|(k, _)| !is_blocked_forward_header(k))
                        .collect();
                    let json = serde_json::to_string(&filtered).unwrap_or_default();
                    (filtered, json)
                }
                Err(_) => return DF_ERR_INVALID_UTF8,
            }
        } else {
            (HashMap::new(), String::new())
        };

        let ctx = &*(handle as *const EngineContext);
        let job_id = Uuid::new_v4().to_string();
        let clean_fname = media_filename(&fname, url_str);

        let dash_rec = download_storage::DownloadRecord {
            id: job_id.clone(),
            kind: download_storage::DownloadKind::Dash,
            parent_id: None,
            url: url_str.to_string(),
            filename: clean_fname.clone(),
            directory: dest.to_string(),
            category: "Video".to_string(),
            connections: connections.clamp(1, 16),
            total_bytes: None,
            status: "queued".to_string(),
            validator: None,
            ranges: true,
            safe_headers_json,
            public_only: is_browser,
            error_code: None,
            error_message: None,
            final_path: None,
            created_at: iso8601_now(),
            updated_at: iso8601_now(),
            completed_at: None,
            speed_limit: 0,
            file_exists_policy: None,
            queue_name: None,
        };
        if let Ok(storage) = ctx.storage.lock() {
            if let Err(e) = storage.upsert_download(&dash_rec) {
                tracing::warn!("[download-ffi] Failed to upsert DASH record: {:?}", e);
            }
        }

        let downloader = Arc::new(download_dash::DashDownloader::new(
            url_str.to_string(),
            PathBuf::from(dest),
            clean_fname,
            headers,
            connections as usize,
            is_browser,
        ));

        register(ctx, &job_id, JobKind::Dash(Some(downloader)), Phase::Ready);
        write_job_id(&job_id, out_job_id, out_job_id_size);
        DF_OK
    })
}

/// Adds a native MPEG-DASH stream download job with an inline MPD manifest string.
///
/// # Safety
/// Pointer arguments must be valid.
#[no_mangle]
pub unsafe extern "C" fn df_download_add_dash_manifest(
    handle: DfEngineHandle,
    manifest_xml: *const c_char,
    base_url: *const c_char,
    filename: *const c_char,
    destination_dir: *const c_char,
    connections: u32,
    headers_json: *const c_char,
    out_job_id: *mut c_char,
    out_job_id_size: u32,
) -> c_int {
    ffi_guard!(DF_ERR_PANIC, {
        if handle.is_null() || manifest_xml.is_null() || destination_dir.is_null() {
            return DF_ERR_NULL_PTR;
        }
        let (xml_str, base_str, fname, dest) = match (
            req_str(manifest_xml),
            opt_str(base_url),
            opt_str(filename),
            req_str(destination_dir),
        ) {
            (Ok(x), Ok(b), Ok(f), Ok(d)) => (x, b.unwrap_or(""), f.unwrap_or("").to_string(), d),
            (Err(e), _, _, _) | (_, Err(e), _, _) | (_, _, Err(e), _) | (_, _, _, Err(e)) => {
                return e
            }
        };

        let headers_opt = opt_str(headers_json).ok().flatten();
        let is_browser = headers_opt.is_some();
        let (headers, safe_headers_json) = if let Some(raw) = headers_opt {
            match serde_json::from_str::<HashMap<String, String>>(raw) {
                Ok(h) => {
                    let filtered: HashMap<String, String> = h
                        .into_iter()
                        .filter(|(k, _)| !is_blocked_forward_header(k))
                        .collect();
                    let json = serde_json::to_string(&filtered).unwrap_or_default();
                    (filtered, json)
                }
                Err(_) => return DF_ERR_INVALID_UTF8,
            }
        } else {
            (HashMap::new(), String::new())
        };

        let ctx = &*(handle as *const EngineContext);
        let job_id = Uuid::new_v4().to_string();
        let clean_fname = media_filename(&fname, base_str);

        // Persist manifest XML to parts_dir/<job_id>.mpd so job survives restarts
        let parts_dir = ctx.parts_dir.clone();
        let _ = std::fs::create_dir_all(&parts_dir);
        let manifest_file = parts_dir.join(format!("{}.mpd", job_id));
        if let Err(e) = std::fs::write(&manifest_file, xml_str) {
            tracing::warn!("[download-ffi] Failed to write DASH manifest: {:?}", e);
        }

        let dash_rec = download_storage::DownloadRecord {
            id: job_id.clone(),
            kind: download_storage::DownloadKind::Dash,
            parent_id: None,
            url: base_str.to_string(),
            filename: clean_fname.clone(),
            directory: dest.to_string(),
            category: "Video".to_string(),
            connections: connections.clamp(1, 16),
            total_bytes: None,
            status: "queued".to_string(),
            validator: None,
            ranges: true,
            safe_headers_json,
            public_only: is_browser,
            error_code: None,
            error_message: None,
            final_path: None,
            created_at: iso8601_now(),
            updated_at: iso8601_now(),
            completed_at: None,
            speed_limit: 0,
            file_exists_policy: None,
            queue_name: None,
        };
        if let Ok(storage) = ctx.storage.lock() {
            if let Err(e) = storage.upsert_download(&dash_rec) {
                tracing::warn!(
                    "[download-ffi] Failed to upsert DASH manifest record: {:?}",
                    e
                );
            }
        }

        let downloader = Arc::new(download_dash::DashDownloader::with_manifest_content(
            xml_str.to_string(),
            base_str.to_string(),
            PathBuf::from(dest),
            clean_fname,
            headers,
            connections as usize,
            is_browser,
        ));

        register(ctx, &job_id, JobKind::Dash(Some(downloader)), Phase::Ready);
        write_job_id(&job_id, out_job_id, out_job_id_size);
        DF_OK
    })
}

/// Adds a native YouTube SABR streaming download job to the engine.
///
/// # Safety
/// Same as `df_download_add_with_headers`.
#[no_mangle]
pub unsafe extern "C" fn df_download_add_sabr(
    handle: DfEngineHandle,
    sabr_json: *const c_char,
    filename: *const c_char,
    destination_dir: *const c_char,
    headers_json: *const c_char,
    out_job_id: *mut c_char,
    out_job_id_size: u32,
) -> c_int {
    ffi_guard!(DF_ERR_PANIC, {
        if handle.is_null() || sabr_json.is_null() || destination_dir.is_null() {
            return DF_ERR_NULL_PTR;
        }
        let (sabr_str, fname, dest) = match (
            req_str(sabr_json),
            opt_str(filename),
            req_str(destination_dir),
        ) {
            (Ok(s), Ok(f), Ok(d)) => (s, f.unwrap_or("").to_string(), d),
            _ => return DF_ERR_INVALID_UTF8,
        };
        let session = match download_sabr::NormalizedSabrSession::parse_from_json(sabr_str) {
            Ok(s) => s,
            Err(e) => {
                tracing::warn!("[download-ffi] Failed to parse SABR session JSON: {:?}", e);
                return DF_ERR_ENGINE;
            }
        };
        let headers: HashMap<String, String> = opt_str(headers_json)
            .ok()
            .flatten()
            .and_then(|s| serde_json::from_str(s).ok())
            .unwrap_or_default();

        let ctx = &*(handle as *const EngineContext);

        // P8-0b: the browser re-sent a video whose job is not finished (its session expired, or the
        // app restarted, which leaves a SABR job without a session). Continue that job with the
        // fresh session instead of adding a duplicate.
        let watch_url = format!("https://www.youtube.com/watch?v={}", session.video_id);
        let existing = ctx.storage.lock().ok().and_then(|st| {
            st.load_all().ok()?.into_iter().find_map(|(r, _)| {
                (r.kind == download_storage::DownloadKind::Sabr
                    && r.url == watch_url
                    && r.status != "complete")
                    .then_some(r.id)
            })
        });
        if let Some(id) = existing {
            let rc = refresh_sabr_job(ctx, &id, session, opt_str(headers_json).ok().flatten());
            if rc == DF_OK || rc == DF_ERR_ALREADY_RUNNING {
                write_job_id(&id, out_job_id, out_job_id_size);
                return DF_OK;
            }
            return rc;
        }

        let job_id = Uuid::new_v4().to_string();
        let clean_fname = if fname.is_empty() {
            format!("{}.mp4", session.video_id)
        } else {
            fname.clone()
        };
        let sabr_rec = download_storage::DownloadRecord {
            id: job_id.clone(),
            kind: download_storage::DownloadKind::Sabr,
            parent_id: None,
            url: format!("https://www.youtube.com/watch?v={}", session.video_id),
            filename: clean_fname,
            directory: dest.to_string(),
            category: "Video".to_string(),
            connections: 1,
            total_bytes: None,
            status: "queued".to_string(),
            validator: None,
            ranges: true,
            safe_headers_json: String::new(),
            public_only: !headers_json.is_null(),
            error_code: None,
            error_message: None,
            final_path: None,
            created_at: iso8601_now(),
            updated_at: iso8601_now(),
            completed_at: None,
            speed_limit: 0,
            file_exists_policy: None,
            queue_name: None,
        };
        if let Ok(storage) = ctx.storage.lock() {
            let _ = storage.upsert_download(&sabr_rec);
        }
        let downloader = Arc::new(download_sabr::SabrDownloader::new(
            session,
            PathBuf::from(dest),
            fname,
            headers,
        ));
        register(ctx, &job_id, JobKind::Sabr(Some(downloader)), Phase::Ready);
        write_job_id(&job_id, out_job_id, out_job_id_size);
        DF_OK
    })
}

fn start_job_internal(shared: &Arc<Shared>, rt: &tokio::runtime::Handle, id: String) -> c_int {
    {
        let active = safe_lock(&shared.active_jobs);
        if let Some(a) = active.get(&id) {
            if a.cancel_token.is_cancelled() {
                a.resume_requested.store(true, Ordering::SeqCst);
                return DF_OK;
            }
            return DF_ERR_ALREADY_RUNNING;
        }
    }
    // The core engine refuses to restart a Complete plain job (A5.13). Stream and FTP jobs do not
    // go through it, so their finished state is checked here: a restored finished job must not
    // download again (A5.20). Storage is read before `jobs` is locked.
    let finished = shared
        .storage
        .lock()
        .ok()
        .and_then(|s| s.get_download(&id).ok().flatten())
        .is_some_and(|r| r.status == "complete");
    if finished {
        let engine_tracked = safe_lock(&shared.jobs)
            .get(&id)
            .is_some_and(|e| matches!(e.kind, JobKind::Plain(_) | JobKind::Adaptive { .. }));
        if !engine_tracked {
            return DF_ERR_ENGINE;
        }
    }
    // P7-9: a page-resolved job whose last run failed (typically: its media URLs expired) is
    // resolved again before it runs, so Start picks up fresh URLs and keeps the bytes.
    let resolve_again = shared.storage.lock().ok().is_some_and(|s| {
        s.resolved_source(&id).ok().flatten().is_some()
            && s.get_download(&id)
                .ok()
                .flatten()
                .is_some_and(|r| r.status == "error")
    });
    enum Action {
        Run,
        Probe,
        Wait,
    }
    let action = {
        let mut jobs = safe_lock(&shared.jobs);
        let Some(entry) = jobs.get_mut(&id) else {
            return DF_ERR_NOT_FOUND;
        };
        match entry.phase {
            // A probe is already running; it will start the job when it finishes.
            Phase::Preparing => {
                entry.start_when_ready = true;
                Action::Wait
            }
            // The last probe failed: probe again, then start.
            Phase::Failed => {
                entry.phase = Phase::Preparing;
                entry.start_when_ready = true;
                Action::Probe
            }
            Phase::Ready if matches!(entry.kind, JobKind::Resolve(_)) || resolve_again => {
                entry.phase = Phase::Preparing;
                entry.start_when_ready = true;
                Action::Probe
            }
            Phase::Ready => Action::Run,
        }
    };
    match action {
        Action::Run => spawn_run(Arc::clone(shared), rt, id),
        Action::Probe => spawn_prepare(Arc::clone(shared), rt, id),
        Action::Wait => {}
    }
    DF_OK
}

/// Writes the in-memory per-job overrides and queue membership to the job's record.
fn persist_job_overrides(shared: &Shared, job_id: &str) {
    let (limit, policy) = shared
        .jobs
        .lock()
        .ok()
        .and_then(|m| m.get(job_id).map(|e| (e.speed_limit, e.file_exists_policy)))
        .unwrap_or_default();
    let queue = shared.scheduler.find_queue_for_job(job_id);
    let conversion = shared
        .conversions
        .lock()
        .ok()
        .and_then(|m| m.get(job_id).cloned());
    if let Ok(st) = shared.storage.lock() {
        let _ = st.set_job_overrides(job_id, limit, policy.map(policy_str), queue.as_deref());
        // A conversion set while the job was still probing is saved now that its record exists.
        if let Some((target, title)) = conversion {
            let (f, k) = target.as_setting();
            let _ = st.set_conversion(job_id, Some((&f, k, title.as_deref())));
        }
    }
    if let Some(q) = queue {
        persist_queue_items(shared, &q);
    }
}

fn policy_str(p: download_files::FileExistsPolicy) -> &'static str {
    match p {
        download_files::FileExistsPolicy::Rename => "rename",
        download_files::FileExistsPolicy::Overwrite => "overwrite",
        download_files::FileExistsPolicy::Ask => "ask",
    }
}

/// Saves a queue's configuration exactly as the scheduler holds it.
fn persist_queue_config(shared: &Shared, name: &str) {
    let Some(q) = shared.scheduler.get_queue(name) else {
        return;
    };
    let c = &q.config;
    let rec = download_storage::QueueRecord {
        name: q.name.clone(),
        schedule_type: match c.schedule_type {
            download_core::scheduler::ScheduleType::Manual => 0,
            download_core::scheduler::ScheduleType::Once => 1,
            download_core::scheduler::ScheduleType::Daily => 2,
            download_core::scheduler::ScheduleType::Weekly => 3,
        },
        start_time_secs: c.start_time_secs,
        stop_time_secs: c.stop_time_secs,
        days_mask: u32::from(c.days_mask),
        max_simultaneous: c.max_simultaneous as u32,
        retry_count: c.retry_count_on_failure,
        power_action: c.power_action.to_u32() as i32,
        is_sync: q.is_sync_queue(),
        sync_interval_secs: c.sync_interval_secs,
        // Saved so a queue that was running (a playlist batch, "Start now") resumes after a
        // restart or a crash.
        is_running: q.is_running,
    };
    if let Ok(st) = shared.storage.lock() {
        let _ = st.save_queue(&rec);
    }
}

fn notify_queue_finished(shared: &Shared, queue_name: &str, action: PowerAction) {
    if let Ok(cb_guard) = shared.queue_finished_callback.lock() {
        if let Some((cb, user_data)) = *cb_guard {
            if let Ok(q_c) = CString::new(queue_name) {
                // SAFETY: callback contract documented in downloadforge.h.
                unsafe {
                    cb(
                        q_c.as_ptr(),
                        action.to_u32() as c_int,
                        user_data as *mut c_void,
                    )
                };
            }
        }
    }
}

/// Saves a queue's waiting and running jobs, in order (finished jobs are known from their status
/// and `queue_name`).
fn persist_queue_items(shared: &Shared, queue_name: &str) {
    if let (Some(items), Ok(st)) = (
        shared.scheduler.get_all_jobs(queue_name),
        shared.storage.lock(),
    ) {
        let _ = st.save_queue_items(queue_name, &items);
    }
}

fn record_status(shared: &Shared, job_id: &str) -> Option<String> {
    shared
        .storage
        .lock()
        .ok()
        .and_then(|st| st.get_download(job_id).ok().flatten())
        .map(|r| r.status)
}

/// Starts jobs the scheduler pulled for `queue_name`. A job that is already complete counts as
/// done, and one that cannot start counts as failed, so it never keeps a concurrency slot.
fn start_queued(
    shared: &Arc<Shared>,
    rt: &tokio::runtime::Handle,
    queue_name: &str,
    jobs: Vec<String>,
) {
    let mut pending: std::collections::VecDeque<String> = jobs.into();
    while let Some(id) = pending.pop_front() {
        let finished = if record_status(shared, &id).as_deref() == Some("complete") {
            Some(shared.scheduler.on_job_completed(queue_name, &id))
        } else {
            match start_job_internal(shared, rt, id.clone()) {
                DF_OK | DF_ERR_ALREADY_RUNNING => None,
                _ => {
                    let (next, _retry, act) = shared.scheduler.on_job_failed(queue_name, &id);
                    Some((next, act))
                }
            }
        };
        if let Some((next, drained)) = finished {
            pending.extend(next);
            if let Some(action) = drained {
                notify_queue_finished(shared, queue_name, action);
            }
        }
    }
    persist_queue_items(shared, queue_name);
}

/// Pauses the jobs a queue stopped (manual stop or the end of its time window).
fn pause_jobs(shared: &Shared, jobs: &[String]) {
    for id in jobs {
        signal_stop(shared, id, DF_STATUS_PAUSED);
    }
}

/// Probes every finished job of a synchronization queue (with the job's own request context, so
/// browser jobs stay public-only, A5.15) and downloads again the ones that changed.
async fn sync_check_queue(
    shared: Arc<Shared>,
    rt: tokio::runtime::Handle,
    queue_name: String,
) -> u32 {
    let completed = shared
        .scheduler
        .get_completed_jobs(&queue_name)
        .unwrap_or_default();
    let mut changed = 0u32;
    for job_id in completed {
        let Some(job) = shared.engine.get_job(&job_id).await else {
            continue;
        };
        let Ok(probe) = shared
            .http_client
            .probe_with_auth(&job.url, job.auth.as_ref())
            .await
        else {
            continue;
        };
        let validator_changed = job.validator != probe.validator;
        let size_changed =
            matches!((job.total_bytes, probe.total_bytes), (Some(a), Some(b)) if a != b);
        if !(validator_changed || size_changed) {
            continue;
        }
        if !matches!(
            shared.engine.restart_job_for_sync(&job_id, &probe).await,
            Ok(true)
        ) {
            continue;
        }
        changed += 1;
        if let Ok(mut jobs) = shared.jobs.lock() {
            if let Some(entry) = jobs.get_mut(&job_id) {
                entry.phase = Phase::Ready;
                entry.file_exists_policy = Some(download_files::FileExistsPolicy::Overwrite);
            }
        }
        let (readded, mut next) = shared.scheduler.reenqueue_changed_job(&queue_name, &job_id);
        if readded {
            if next.is_empty() {
                next = shared.scheduler.start_queue(&queue_name);
            }
            start_queued(&shared, &rt, &queue_name, next);
        }
    }
    changed
}

/// Starts or resumes a download job asynchronously.
///
/// Returns `DF_ERR_ALREADY_RUNNING` if the job is actively downloading. If the job is still being
/// probed it starts as soon as the probe completes; if it is winding down after a pause/stop it
/// restarts as soon as the previous run has released its files.
///
/// # Safety
/// `handle` must be a live engine handle and `job_id` a valid NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn df_download_start(handle: DfEngineHandle, job_id: *const c_char) -> c_int {
    ffi_guard!(DF_ERR_PANIC, {
        if handle.is_null() || job_id.is_null() {
            return DF_ERR_NULL_PTR;
        }
        let id = match req_str(job_id) {
            Ok(s) => s.to_string(),
            Err(e) => return e,
        };
        let ctx = &*(handle as *const EngineContext);
        start_job_internal(&ctx.shared, ctx.runtime.handle(), id)
    })
}

fn signal_stop(ctx: &Shared, id: &str, mode: c_int) -> bool {
    let mut found = false;
    if let Some(a) = safe_lock(&ctx.active_jobs).get(id) {
        a.stop_mode.store(mode as u8, Ordering::SeqCst);
        a.resume_requested.store(false, Ordering::SeqCst);
        a.cancel_token.cancel();
        found = true;
    }
    let was_waiting = {
        let mut jobs = safe_lock(&ctx.jobs);
        match jobs.get_mut(id) {
            Some(e) => {
                std::mem::take(&mut e.start_when_ready) || (!found && e.phase != Phase::Failed)
            }
            None => false,
        }
    };
    if !found && was_waiting {
        emit_status(ctx, id, &Snapshot::default(), mode, None);
        return true;
    }
    found
}

/// Pauses an active download job (keeps progress; `df_download_start` resumes it).
///
/// # Safety
/// `handle` must be a live engine handle and `job_id` a valid NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn df_download_pause(handle: DfEngineHandle, job_id: *const c_char) -> c_int {
    ffi_guard!(DF_ERR_PANIC, {
        if handle.is_null() || job_id.is_null() {
            return DF_ERR_NULL_PTR;
        }
        let Ok(id) = req_str(job_id) else {
            return DF_ERR_INVALID_UTF8;
        };
        let ctx = &*(handle as *const EngineContext);
        if signal_stop(ctx, id, DF_STATUS_PAUSED) {
            DF_OK
        } else {
            DF_ERR_NOT_FOUND
        }
    })
}

/// Stops an active download job (reported as CANCELLED/stopped; progress is kept for resume).
///
/// # Safety
/// `handle` must be a live engine handle and `job_id` a valid NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn df_download_stop(handle: DfEngineHandle, job_id: *const c_char) -> c_int {
    ffi_guard!(DF_ERR_PANIC, {
        if handle.is_null() || job_id.is_null() {
            return DF_ERR_NULL_PTR;
        }
        let Ok(id) = req_str(job_id) else {
            return DF_ERR_INVALID_UTF8;
        };
        let ctx = &*(handle as *const EngineContext);
        if signal_stop(ctx, id, DF_STATUS_CANCELLED) {
            DF_OK
        } else {
            DF_ERR_NOT_FOUND
        }
    })
}

/// Stops every running or pending job. Returns the number of jobs signalled.
///
/// # Safety
/// `handle` must be a live engine handle.
#[no_mangle]
pub unsafe extern "C" fn df_download_stop_all(handle: DfEngineHandle) -> c_int {
    ffi_guard!(DF_ERR_PANIC, {
        if handle.is_null() {
            return DF_ERR_NULL_PTR;
        }
        let ctx = &*(handle as *const EngineContext);
        let mut ids: Vec<String> = safe_lock(&ctx.active_jobs).keys().cloned().collect();
        ids.extend(
            safe_lock(&ctx.jobs)
                .iter()
                .filter(|(_, e)| e.start_when_ready)
                .map(|(k, _)| k.clone()),
        );
        ids.sort();
        ids.dedup();
        ids.iter()
            .filter(|id| signal_stop(ctx, id, DF_STATUS_CANCELLED))
            .count() as c_int
    })
}

/// Removes a job: stops it if running, forgets it and deletes its partial data (`.part` files).
/// Completed output files are never touched; deleting them is the caller's decision.
///
/// # Safety
/// `handle` must be a live engine handle and `job_id` a valid NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn df_download_remove(
    handle: DfEngineHandle,
    job_id: *const c_char,
) -> c_int {
    ffi_guard!(DF_ERR_PANIC, {
        if handle.is_null() || job_id.is_null() {
            return DF_ERR_NULL_PTR;
        }
        let Ok(id) = req_str(job_id) else {
            return DF_ERR_INVALID_UTF8;
        };
        let ctx = &*(handle as *const EngineContext);
        // A deleted job leaves its queue, so it never holds a slot or blocks the queue from draining.
        if let Some((queue, next, drained)) = ctx.scheduler.forget_job(id) {
            start_queued(&ctx.shared, ctx.runtime.handle(), &queue, next);
            if let Some(action) = drained {
                notify_queue_finished(ctx, &queue, action);
            }
        }
        let running = safe_lock(&ctx.active_jobs).get(id).map(|a| {
            a.stop_mode
                .store(DF_STATUS_CANCELLED as u8, Ordering::SeqCst);
            a.resume_requested.store(false, Ordering::SeqCst);
            a.cancel_token.cancel();
        });
        // Leave the jobs map first: a status write from the ending run then finds neither the job
        // nor its record and creates nothing (no deleted job comes back after a restart).
        let entry = safe_lock(&ctx.jobs).remove(id);
        let _ = safe_lock(&ctx.storage).delete_download(id);
        let _ = safe_lock(&ctx.storage).delete_children_of(id);
        let Some(entry) = entry else {
            return if running.is_some() {
                DF_OK
            } else {
                DF_ERR_NOT_FOUND
            };
        };
        // Stream and FTP jobs keep their partial state as `<id>.*` files in the parts directory.
        let own_parts = matches!(
            entry.kind,
            JobKind::Ftp(..) | JobKind::Hls(_) | JobKind::Dash(_) | JobKind::Sabr(_)
        );
        let engine_ids = match entry.kind {
            JobKind::Plain(_) => vec![id.to_string()],
            JobKind::Adaptive {
                video_job_id,
                audio_job_id,
                ..
            } => vec![video_job_id, audio_job_id],
            JobKind::Sabr(_) => vec![],
            JobKind::Hls(_) => vec![],
            JobKind::Dash(_) => vec![],
            JobKind::Ftp(..) => vec![],
            JobKind::Resolve(_) => vec![],
            JobKind::Torrent { .. } => vec![],
        };
        let shared = Arc::clone(&ctx.shared);
        let id = id.to_string();
        ctx.runtime.spawn(async move {
            // Wait (bounded) for the run to release its part files before deleting them.
            for _ in 0..100 {
                if !safe_lock(&shared.active_jobs).contains_key(&id) {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            }
            if own_parts {
                discard_parts(&shared.parts_dir, &id);
            }
            for eid in engine_ids {
                if let Err(e) = shared.engine.remove_job(&eid).await {
                    tracing::warn!("[DownloadForge FFI] cleanup of job {} failed: {}", eid, e);
                }
            }
        });
        DF_OK
    })
}

/// Returns an array of snapshots for all downloads (both active and persisted).
///
/// # Safety
/// Pointer arguments must be valid. `out_list` must be freed with `df_download_list_free`.
#[no_mangle]
pub unsafe extern "C" fn df_download_list(
    handle: DfEngineHandle,
    out_list: *mut *mut DfJobInfo,
    out_count: *mut u32,
) -> c_int {
    ffi_guard!(DF_ERR_PANIC, {
        if handle.is_null() || out_list.is_null() || out_count.is_null() {
            return DF_ERR_NULL_PTR;
        }
        let ctx = &*(handle as *const EngineContext);
        let storage = safe_lock(&ctx.storage);
        let rows = match storage.load_all() {
            Ok(r) => r,
            Err(_) => return DF_ERR_ENGINE,
        };

        let children: HashMap<String, Vec<(DownloadRecord, Vec<SegmentRecord>)>> = {
            let mut map: HashMap<String, Vec<_>> = HashMap::new();
            for (r, s) in &rows {
                if let Some(pid) = &r.parent_id {
                    map.entry(pid.clone())
                        .or_default()
                        .push((r.clone(), s.clone()));
                }
            }
            map
        };

        let mut list = Vec::with_capacity(rows.len());
        for (rec, segs) in rows {
            if rec.parent_id.is_some() {
                continue;
            }

            let (total, downloaded) = if rec.kind == DownloadKind::Adaptive {
                if let Some(child_list) = children.get(&rec.id) {
                    let mut sum_tot = 0u64;
                    let mut sum_dl = 0u64;
                    let mut has_tot = true;
                    for (cr, csegs) in child_list {
                        if let Some(tb) = cr.total_bytes {
                            sum_tot += tb;
                        } else {
                            has_tot = false;
                        }
                        sum_dl += csegs.iter().map(|s| s.downloaded).sum::<u64>();
                    }
                    let tot = if let Some(tb) = rec.total_bytes {
                        tb
                    } else if has_tot && sum_tot > 0 {
                        sum_tot
                    } else {
                        0
                    };
                    let dl = if rec.status == "complete" && tot > 0 {
                        tot
                    } else {
                        sum_dl
                    };
                    (tot, dl)
                } else {
                    (
                        rec.total_bytes.unwrap_or(0),
                        if rec.status == "complete" {
                            rec.total_bytes.unwrap_or(0)
                        } else {
                            0
                        },
                    )
                }
            } else {
                // A finished job is fully downloaded whatever its kind (DASH, FTP and torrent
                // jobs keep no engine segments: they listed 0 bytes after a restart).
                let tot = rec.total_bytes.unwrap_or(0);
                let dl = if rec.status == "complete" && tot > 0 {
                    tot
                } else {
                    segs.iter().map(|s| s.downloaded).sum()
                };
                (tot, dl)
            };

            let status = status_code(
                DownloadStatus::from_str_opt(&rec.status).unwrap_or(DownloadStatus::Paused),
            );

            let id = CString::new(rec.id).unwrap_or_default().into_raw();
            let url = CString::new(rec.url).unwrap_or_default().into_raw();
            let filename = CString::new(rec.filename).unwrap_or_default().into_raw();
            let directory = CString::new(rec.directory).unwrap_or_default().into_raw();
            let final_path = rec
                .final_path
                .map(|p| CString::new(p).unwrap_or_default().into_raw())
                .unwrap_or(std::ptr::null_mut());
            let error_code = rec
                .error_code
                .map(|c| CString::new(c).unwrap_or_default().into_raw())
                .unwrap_or(std::ptr::null_mut());
            let error_message = rec
                .error_message
                .map(|m| CString::new(m).unwrap_or_default().into_raw())
                .unwrap_or(std::ptr::null_mut());
            let category = CString::new(rec.category).unwrap_or_default().into_raw();

            list.push(DfJobInfo {
                id,
                url,
                filename,
                directory,
                final_path,
                total_bytes: total,
                downloaded_bytes: downloaded,
                status,
                error_code,
                error_message,
                category,
            });
        }

        if list.is_empty() {
            *out_list = std::ptr::null_mut();
            *out_count = 0;
            return DF_OK;
        }

        *out_count = list.len() as u32;
        let mut boxed_slice = list.into_boxed_slice();
        *out_list = boxed_slice.as_mut_ptr();
        std::mem::forget(boxed_slice);
        DF_OK
    })
}

/// Frees a download list allocated by `df_download_list`.
///
/// # Safety
/// `list` must be a pointer returned by `df_download_list` with corresponding `count`.
#[no_mangle]
pub unsafe extern "C" fn df_download_list_free(list: *mut DfJobInfo, count: u32) {
    ffi_guard!((), {
        if list.is_null() || count == 0 {
            return;
        }
        let len = count as usize;
        let slice = std::slice::from_raw_parts_mut(list, len);
        for item in slice.iter_mut() {
            if !item.id.is_null() {
                let _ = CString::from_raw(item.id as *mut c_char);
            }
            if !item.url.is_null() {
                let _ = CString::from_raw(item.url as *mut c_char);
            }
            if !item.filename.is_null() {
                let _ = CString::from_raw(item.filename as *mut c_char);
            }
            if !item.directory.is_null() {
                let _ = CString::from_raw(item.directory as *mut c_char);
            }
            if !item.final_path.is_null() {
                let _ = CString::from_raw(item.final_path as *mut c_char);
            }
            if !item.error_code.is_null() {
                let _ = CString::from_raw(item.error_code as *mut c_char);
            }
            if !item.error_message.is_null() {
                let _ = CString::from_raw(item.error_message as *mut c_char);
            }
            if !item.category.is_null() {
                let _ = CString::from_raw(item.category as *mut c_char);
            }
        }
        let ptr = std::ptr::slice_from_raw_parts_mut(list, len);
        let _ = Box::from_raw(ptr);
    })
}

/// Updates the category of a download job in database storage.
///
/// # Safety
/// Pointer arguments must be valid.
#[no_mangle]
pub unsafe extern "C" fn df_download_set_category(
    handle: DfEngineHandle,
    job_id: *const c_char,
    category: *const c_char,
) -> c_int {
    ffi_guard!(DF_ERR_PANIC, {
        if handle.is_null() || job_id.is_null() || category.is_null() {
            return DF_ERR_NULL_PTR;
        }
        let (id_str, cat_str) = match (req_str(job_id), req_str(category)) {
            (Ok(i), Ok(c)) => (i, c),
            _ => return DF_ERR_INVALID_UTF8,
        };
        let ctx = &*(handle as *const EngineContext);
        let storage = safe_lock(&ctx.storage);
        match storage.set_category(id_str, cat_str) {
            Ok(true) => DF_OK,
            Ok(false) => DF_ERR_NOT_FOUND,
            Err(_) => DF_ERR_ENGINE,
        }
    })
}

/// Sets the global download speed limit across all active downloads in KB/s.
/// Pass 0 for unlimited speed.
///
/// # Safety
/// Pointer arguments must be valid.
#[no_mangle]
pub unsafe extern "C" fn df_set_global_speed_limit(handle: DfEngineHandle, kbps: u64) -> c_int {
    ffi_guard!(DF_ERR_PANIC, {
        if handle.is_null() {
            return DF_ERR_NULL_PTR;
        }
        let ctx = &*(handle as *const EngineContext);
        ctx.engine.set_global_speed_limit(kbps);
        DF_OK
    })
}

/// Sets the speed limit for a specific download job in KB/s.
/// Pass 0 for unlimited speed.
///
/// # Safety
/// Pointer arguments must be valid.
#[no_mangle]
pub unsafe extern "C" fn df_set_job_speed_limit(
    handle: DfEngineHandle,
    job_id: *const c_char,
    kbps: u64,
) -> c_int {
    ffi_guard!(DF_ERR_PANIC, {
        if handle.is_null() || job_id.is_null() {
            return DF_ERR_NULL_PTR;
        }
        let id_str = match req_str(job_id) {
            Ok(s) => s,
            Err(e) => return e,
        };
        let ctx = &*(handle as *const EngineContext);
        // Remember it for the next run first (the engine job may not exist yet while probing),
        // then apply it to a transfer that is already running.
        let known = match ctx.jobs.lock() {
            Ok(mut jobs) => jobs
                .get_mut(id_str)
                .map(|entry| entry.speed_limit = Some(kbps))
                .is_some(),
            Err(_) => return DF_ERR_ENGINE,
        };
        let found = ctx
            .runtime
            .block_on(ctx.engine.set_job_speed_limit(id_str, kbps));
        if known || found {
            if let Ok(st) = ctx.storage.lock() {
                let _ = st.set_job_overrides(id_str, Some(kbps), None, None);
            }
            DF_OK
        } else {
            DF_ERR_NOT_FOUND
        }
    })
}

/// Overrides the file-exists policy for one job: `"rename"`, `"overwrite"` or `"ask"`, or an
/// empty string to fall back to the `downloads.duplicate_policy` setting. Used when the user has
/// already answered the `Ask` prompt before the download starts (P4-2). In memory only.
///
/// # Safety
/// Pointer arguments must be valid.
#[no_mangle]
pub unsafe extern "C" fn df_download_set_file_exists_policy(
    handle: DfEngineHandle,
    job_id: *const c_char,
    policy: *const c_char,
) -> c_int {
    ffi_guard!(DF_ERR_PANIC, {
        if handle.is_null() || job_id.is_null() || policy.is_null() {
            return DF_ERR_NULL_PTR;
        }
        let id_str = match req_str(job_id) {
            Ok(s) => s,
            Err(e) => return e,
        };
        let policy = match req_str(policy).map(|p| p.trim().to_ascii_lowercase()) {
            Ok(p) if p.is_empty() => None,
            Ok(p) if p == "rename" => Some(download_files::FileExistsPolicy::Rename),
            Ok(p) if p == "overwrite" => Some(download_files::FileExistsPolicy::Overwrite),
            Ok(p) if p == "ask" => Some(download_files::FileExistsPolicy::Ask),
            Ok(_) => return DF_ERR_ENGINE,
            Err(e) => return e,
        };
        let ctx = &*(handle as *const EngineContext);
        let known = match ctx.jobs.lock() {
            Ok(mut jobs) => jobs
                .get_mut(id_str)
                .map(|entry| entry.file_exists_policy = policy)
                .is_some(),
            Err(_) => return DF_ERR_ENGINE,
        };
        let found = ctx
            .runtime
            .block_on(ctx.engine.set_job_file_exists_policy(id_str, policy));
        if known || found {
            if let Ok(st) = ctx.storage.lock() {
                let pol_str = match policy {
                    Some(download_files::FileExistsPolicy::Rename) => "rename",
                    Some(download_files::FileExistsPolicy::Overwrite) => "overwrite",
                    Some(download_files::FileExistsPolicy::Ask) => "ask",
                    None => "",
                };
                let _ = st.set_job_overrides(id_str, None, Some(pol_str), None);
            }
            DF_OK
        } else {
            DF_ERR_NOT_FOUND
        }
    })
}

/// Retrieves the speed limit for a job in KB/s (0 = unlimited).
///
/// # Safety
/// Pointer arguments must be valid.
#[no_mangle]
pub unsafe extern "C" fn df_download_get_speed_limit(
    handle: DfEngineHandle,
    job_id: *const c_char,
    out_kbps: *mut u64,
) -> c_int {
    ffi_guard!(DF_ERR_PANIC, {
        if handle.is_null() || job_id.is_null() || out_kbps.is_null() {
            return DF_ERR_NULL_PTR;
        }
        let id_str = match req_str(job_id) {
            Ok(s) => s,
            Err(e) => return e,
        };
        let ctx = &*(handle as *const EngineContext);
        if let Ok(jobs) = ctx.jobs.lock() {
            if let Some(entry) = jobs.get(id_str) {
                *out_kbps = entry.speed_limit.unwrap_or(0);
                return DF_OK;
            }
        }
        if let Ok(st) = ctx.storage.lock() {
            if let Ok(Some(rec)) = st.get_download(id_str) {
                *out_kbps = rec.speed_limit;
                return DF_OK;
            }
        }
        DF_ERR_NOT_FOUND
    })
}

/// Retrieves the file-exists policy override for a job ("rename", "overwrite", "ask", or "" if unset).
///
/// # Safety
/// Pointer arguments must be valid.
#[no_mangle]
pub unsafe extern "C" fn df_download_get_file_exists_policy(
    handle: DfEngineHandle,
    job_id: *const c_char,
    out_buf: *mut c_char,
    out_size: u32,
) -> c_int {
    ffi_guard!(DF_ERR_PANIC, {
        if handle.is_null() || job_id.is_null() || out_buf.is_null() || out_size == 0 {
            return DF_ERR_NULL_PTR;
        }
        let id_str = match req_str(job_id) {
            Ok(s) => s,
            Err(e) => return e,
        };
        let ctx = &*(handle as *const EngineContext);
        let mut policy_str = String::new();
        let mut found = false;

        if let Ok(jobs) = ctx.jobs.lock() {
            if let Some(entry) = jobs.get(id_str) {
                found = true;
                if let Some(p) = entry.file_exists_policy {
                    policy_str = match p {
                        download_files::FileExistsPolicy::Rename => "rename".to_string(),
                        download_files::FileExistsPolicy::Overwrite => "overwrite".to_string(),
                        download_files::FileExistsPolicy::Ask => "ask".to_string(),
                    };
                }
            }
        }
        if !found {
            if let Ok(st) = ctx.storage.lock() {
                if let Ok(Some(rec)) = st.get_download(id_str) {
                    found = true;
                    if let Some(p) = rec.file_exists_policy {
                        policy_str = p;
                    }
                }
            }
        }
        if !found {
            return DF_ERR_NOT_FOUND;
        }
        let c_str = match CString::new(policy_str) {
            Ok(s) => s,
            Err(_) => return DF_ERR_INVALID_UTF8,
        };
        let bytes = c_str.as_bytes_with_nul();
        if bytes.len() > out_size as usize {
            return DF_ERR_ENGINE;
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr() as *const c_char, out_buf, bytes.len());
        DF_OK
    })
}

/// Retrieves the queue name assigned to a job (or "" if not in a queue).
///
/// # Safety
/// Pointer arguments must be valid.
#[no_mangle]
pub unsafe extern "C" fn df_download_get_queue_name(
    handle: DfEngineHandle,
    job_id: *const c_char,
    out_buf: *mut c_char,
    out_size: u32,
) -> c_int {
    ffi_guard!(DF_ERR_PANIC, {
        if handle.is_null() || job_id.is_null() || out_buf.is_null() || out_size == 0 {
            return DF_ERR_NULL_PTR;
        }
        let id_str = match req_str(job_id) {
            Ok(s) => s,
            Err(e) => return e,
        };
        let ctx = &*(handle as *const EngineContext);
        let in_jobs = ctx
            .jobs
            .lock()
            .map(|j| j.contains_key(id_str))
            .unwrap_or(false);
        let mut in_storage = false;
        let mut q_name = ctx.scheduler.find_queue_for_job(id_str).unwrap_or_default();
        if let Ok(st) = ctx.storage.lock() {
            if let Ok(Some(rec)) = st.get_download(id_str) {
                in_storage = true;
                if q_name.is_empty() {
                    if let Some(qn) = rec.queue_name {
                        q_name = qn;
                    }
                }
            }
        }
        if !in_jobs && !in_storage && q_name.is_empty() {
            return DF_ERR_NOT_FOUND;
        }
        let c_str = match CString::new(q_name) {
            Ok(s) => s,
            Err(_) => return DF_ERR_INVALID_UTF8,
        };
        let bytes = c_str.as_bytes_with_nul();
        if bytes.len() > out_size as usize {
            return DF_ERR_ENGINE;
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr() as *const c_char, out_buf, bytes.len());
        DF_OK
    })
}

/// Updates the URL and authentication headers for an existing download job (e.g. after expiry).
/// Validates that the resource size and validator match before accepting; otherwise reports REFRESH_MISMATCH.
///
/// # Safety
/// Pointer arguments must be valid.
#[no_mangle]
pub unsafe extern "C" fn df_download_refresh_url(
    handle: DfEngineHandle,
    job_id: *const c_char,
    new_url: *const c_char,
    headers_json: *const c_char,
) -> c_int {
    ffi_guard!(DF_ERR_PANIC, {
        if handle.is_null() || job_id.is_null() || new_url.is_null() {
            return DF_ERR_NULL_PTR;
        }
        let (id_str, new_url_str) = match (req_str(job_id), req_str(new_url)) {
            (Ok(i), Ok(u)) => (i, u),
            _ => return DF_ERR_INVALID_UTF8,
        };
        let ctx = &*(handle as *const EngineContext);

        // Only an idle plain job can change address. A running transfer still uses the old URL;
        // adaptive/SABR tracks are re-picked from the browser instead (Phase 6).
        if ctx
            .active_jobs
            .lock()
            .map(|a| a.contains_key(id_str))
            .unwrap_or(false)
        {
            return DF_ERR_ALREADY_RUNNING;
        }
        match ctx
            .jobs
            .lock()
            .ok()
            .and_then(|m| m.get(id_str).map(|e| e.kind.clone()))
        {
            Some(JobKind::Plain(_)) | None => {}
            Some(_) => return DF_ERR_ENGINE,
        }

        // Retrieve existing job context and its public_only policy
        let (existing_public_only, existing_total, existing_validator) = {
            let storage = match ctx.storage.lock() {
                Ok(s) => s,
                Err(_) => return DF_ERR_ENGINE,
            };
            match storage.get_download(id_str) {
                Ok(Some(rec)) => (
                    rec.public_only,
                    rec.total_bytes.filter(|&t| t > 0),
                    rec.validator,
                ),
                _ => return DF_ERR_NOT_FOUND,
            }
        };

        // Parse new auth, preserving public_only (Contract A5.15)
        let mut new_auth = parse_auth_from_headers_json(new_url_str, headers_json);
        if existing_public_only {
            if let Some(ref mut a) = new_auth {
                a.public_only = true;
            } else {
                new_auth = Some(RequestAuth {
                    public_only: true,
                    ..Default::default()
                });
            }
        }

        // Probe the new URL
        let probe = match ctx.runtime.block_on(
            ctx.http_client
                .probe_with_auth(new_url_str, new_auth.as_ref()),
        ) {
            Ok(p) => p,
            Err(e) => {
                let code = e.code();
                let msg = e.to_string();
                emit_status(
                    &ctx.shared,
                    id_str,
                    &Snapshot::default(),
                    DF_STATUS_ERROR,
                    Some((&code, &msg)),
                );
                return DF_ERR_ENGINE;
            }
        };

        // The kept bytes are only valid for the same file: the size must be known and equal, and
        // when both sides send a validator it must match too.
        let size_mismatch = match (existing_total, probe.total_bytes) {
            (Some(e), Some(p)) => e != p,
            (Some(_), None) => true,
            _ => false,
        };
        let validator_mismatch = match (&existing_validator, &probe.validator) {
            (Some(e), Some(p)) if !e.is_empty() && !p.is_empty() => e != p,
            _ => false,
        };

        if size_mismatch || validator_mismatch {
            emit_status(
                &ctx.shared,
                id_str,
                &Snapshot::default(),
                DF_STATUS_ERROR,
                Some((
                    "REFRESH_MISMATCH",
                    "The refreshed link points to a different file or size and cannot be used.",
                )),
            );
            return DF_ERR_ENGINE;
        }

        // Engine first: it refuses a job that is not idle, and then nothing else has changed.
        match ctx.runtime.block_on(ctx.engine.refresh_job_url(
            id_str,
            new_url_str,
            new_auth.clone(),
        )) {
            Ok(()) => {}
            Err(EngineError::NotFound(_)) => return DF_ERR_NOT_FOUND,
            Err(_) => return DF_ERR_ENGINE,
        }

        // Update shared jobs spec
        {
            let mut jobs = safe_lock(&ctx.jobs);
            if let Some(entry) = jobs.get_mut(id_str) {
                if let JobKind::Plain(ref mut s) = entry.kind {
                    s.url = new_url_str.to_string();
                    s.auth = new_auth.clone();
                }
                entry.phase = Phase::Ready;
            }
        }

        // Update storage
        {
            let storage = safe_lock(&ctx.storage);
            if let Ok(Some(mut rec)) = storage.get_download(id_str) {
                rec.url = new_url_str.to_string();
                let (safe_json, pub_only) = extract_safe_headers_and_public_only(new_auth.as_ref());
                rec.safe_headers_json = safe_json;
                rec.public_only = pub_only;
                rec.status = "queued".to_string();
                rec.error_code = None;
                rec.error_message = None;
                rec.updated_at = iso8601_now();
                let _ = storage.upsert_download(&rec);
            }
        }

        emit_status(
            &ctx.shared,
            id_str,
            &Snapshot::default(),
            DF_STATUS_QUEUED,
            None,
        );

        DF_OK
    })
}

/// Refreshes the streaming links for an adaptive video+audio job while preserving downloaded bytes.
///
/// # Safety
/// Pointer arguments must be valid.
#[no_mangle]
pub unsafe extern "C" fn df_download_refresh_adaptive(
    handle: DfEngineHandle,
    job_id: *const c_char,
    new_video_url: *const c_char,
    new_audio_url: *const c_char,
    headers_json: *const c_char,
) -> c_int {
    ffi_guard!(DF_ERR_PANIC, {
        if handle.is_null()
            || job_id.is_null()
            || new_video_url.is_null()
            || new_audio_url.is_null()
        {
            return DF_ERR_NULL_PTR;
        }
        let (id_str, video_url, audio_url) = match (
            req_str(job_id),
            req_str(new_video_url),
            req_str(new_audio_url),
        ) {
            (Ok(i), Ok(v), Ok(a)) => (i, v, a),
            _ => return DF_ERR_INVALID_UTF8,
        };
        let ctx = &*(handle as *const EngineContext);

        if ctx
            .active_jobs
            .lock()
            .map(|a| a.contains_key(id_str))
            .unwrap_or(false)
        {
            return DF_ERR_ALREADY_RUNNING;
        }

        let (v_id, a_id) = match ctx
            .jobs
            .lock()
            .ok()
            .and_then(|m| m.get(id_str).map(|e| e.kind.clone()))
        {
            Some(JobKind::Adaptive {
                video_job_id,
                audio_job_id,
                ..
            }) => (video_job_id, audio_job_id),
            Some(_) => return DF_ERR_ENGINE,
            None => return DF_ERR_NOT_FOUND,
        };

        let existing_public_only = {
            let storage = match ctx.storage.lock() {
                Ok(s) => s,
                Err(_) => return DF_ERR_ENGINE,
            };
            match storage.get_download(id_str) {
                Ok(Some(rec)) => rec.public_only,
                _ => return DF_ERR_NOT_FOUND,
            }
        };

        let mut v_auth = parse_auth_from_headers_json(video_url, headers_json);
        let mut a_auth = parse_auth_from_headers_json(audio_url, headers_json);
        if existing_public_only {
            if let Some(ref mut a) = v_auth {
                a.public_only = true;
            } else {
                v_auth = Some(RequestAuth {
                    public_only: true,
                    ..Default::default()
                });
            }
            if let Some(ref mut a) = a_auth {
                a.public_only = true;
            } else {
                a_auth = Some(RequestAuth {
                    public_only: true,
                    ..Default::default()
                });
            }
        }

        let mut need_prepare = false;
        if !v_id.is_empty() {
            match ctx
                .runtime
                .block_on(ctx.engine.refresh_job_url(&v_id, video_url, v_auth.clone()))
            {
                Ok(_) => {}
                Err(download_core::EngineError::NotFound(_)) => {
                    need_prepare = true;
                }
                Err(_) => return DF_ERR_ENGINE,
            }
        } else {
            need_prepare = true;
        }
        if !a_id.is_empty() {
            match ctx
                .runtime
                .block_on(ctx.engine.refresh_job_url(&a_id, audio_url, a_auth.clone()))
            {
                Ok(_) => {}
                Err(download_core::EngineError::NotFound(_)) => {
                    need_prepare = true;
                }
                Err(_) => return DF_ERR_ENGINE,
            }
        } else {
            need_prepare = true;
        }

        {
            let mut jobs = safe_lock(&ctx.jobs);
            if let Some(entry) = jobs.get_mut(id_str) {
                if let JobKind::Adaptive {
                    ref mut video,
                    ref mut audio,
                    ..
                } = entry.kind
                {
                    video.url = video_url.to_string();
                    video.auth = v_auth.clone();
                    audio.url = audio_url.to_string();
                    audio.auth = a_auth.clone();
                }
                entry.phase = Phase::Ready;
            }
        }

        {
            let storage = safe_lock(&ctx.storage);
            if let Ok(Some(mut rec)) = storage.get_download(id_str) {
                rec.url = video_url.to_string();
                let (safe_json, pub_only) = extract_safe_headers_and_public_only(v_auth.as_ref());
                rec.safe_headers_json = safe_json;
                rec.public_only = pub_only;
                rec.status = "queued".to_string();
                rec.error_code = None;
                rec.error_message = None;
                rec.updated_at = iso8601_now();
                let _ = storage.upsert_download(&rec);
            }
        }

        if need_prepare {
            spawn_prepare(
                Arc::clone(&ctx.shared),
                ctx.runtime.handle(),
                id_str.to_string(),
            );
        }

        emit_status(
            &ctx.shared,
            id_str,
            &Snapshot::default(),
            DF_STATUS_QUEUED,
            None,
        );

        DF_OK
    })
}

/// Refreshes an expired or failed YouTube SABR streaming download job with fresh session JSON.
///
/// # Safety
/// Pointer arguments must be valid.
#[no_mangle]
pub unsafe extern "C" fn df_download_refresh_sabr(
    handle: DfEngineHandle,
    job_id: *const c_char,
    sabr_json: *const c_char,
    headers_json: *const c_char,
) -> c_int {
    ffi_guard!(DF_ERR_PANIC, {
        if handle.is_null() || job_id.is_null() || sabr_json.is_null() {
            return DF_ERR_NULL_PTR;
        }
        let (id_str, sabr_str) = match (req_str(job_id), req_str(sabr_json)) {
            (Ok(i), Ok(s)) => (i, s),
            _ => return DF_ERR_INVALID_UTF8,
        };
        let ctx = &*(handle as *const EngineContext);
        let session = match download_sabr::NormalizedSabrSession::parse_from_json(sabr_str) {
            Ok(s) => s,
            Err(_) => return DF_ERR_ENGINE,
        };
        refresh_sabr_job(ctx, id_str, session, opt_str(headers_json).ok().flatten())
    })
}

/// Gives an existing SABR job a fresh browser session and puts it back to Queued (P8-0b).
/// Used by `df_download_refresh_sabr` and by `df_download_add_sabr` when the browser re-sends
/// a video whose job failed (the production path: the user clicks the video again).
fn refresh_sabr_job(
    ctx: &EngineContext,
    id_str: &str,
    session: download_sabr::NormalizedSabrSession,
    headers_json: Option<&str>,
) -> c_int {
    if ctx
        .active_jobs
        .lock()
        .map(|a| a.contains_key(id_str))
        .unwrap_or(false)
    {
        return DF_ERR_ALREADY_RUNNING;
    }

    let (dest_dir, filename) = {
        let storage = match ctx.storage.lock() {
            Ok(s) => s,
            Err(_) => return DF_ERR_ENGINE,
        };
        match storage.get_download(id_str) {
            Ok(Some(rec)) => {
                if rec.kind != download_storage::DownloadKind::Sabr {
                    return DF_ERR_ENGINE;
                }
                (rec.directory.clone(), rec.filename.clone())
            }
            _ => return DF_ERR_NOT_FOUND,
        }
    };

    let headers: HashMap<String, String> = headers_json
        .and_then(|s| serde_json::from_str::<HashMap<String, String>>(s).ok())
        .unwrap_or_default()
        .into_iter()
        .filter(|(k, _)| !is_blocked_forward_header(k))
        .collect();

    let downloader = Arc::new(download_sabr::SabrDownloader::new(
        session,
        PathBuf::from(&dest_dir),
        filename,
        headers,
    ));

    {
        let mut jobs = match ctx.jobs.lock() {
            Ok(j) => j,
            Err(_) => return DF_ERR_ENGINE,
        };
        if let Some(entry) = jobs.get_mut(id_str) {
            entry.kind = JobKind::Sabr(Some(downloader));
            entry.phase = Phase::Ready;
        } else {
            return DF_ERR_NOT_FOUND;
        }
    }

    {
        if let Ok(storage) = ctx.storage.lock() {
            if let Ok(Some(mut rec)) = storage.get_download(id_str) {
                rec.status = "queued".to_string();
                rec.error_code = None;
                rec.error_message = None;
                rec.updated_at = iso8601_now();
                if headers_json.is_some() || rec.public_only {
                    rec.public_only = true;
                }
                let _ = storage.upsert_download(&rec);
            }
        }
    }

    emit_status(
        &ctx.shared,
        id_str,
        &Snapshot::default(),
        DF_STATUS_QUEUED,
        None,
    );

    DF_OK
}

/// Registers a callback invoked whenever a setting is updated.
///
/// # Safety
/// Pointer arguments must be NULL or valid for the call.
#[no_mangle]
pub unsafe extern "C" fn df_settings_set_change_callback(
    handle: DfEngineHandle,
    callback: Option<DfSettingsChangeCallback>,
    user_data: *mut c_void,
) {
    ffi_guard!((), {
        if handle.is_null() {
            return;
        }
        let ctx = &*(handle as *const EngineContext);
        if let Ok(mut guard) = ctx.settings_callback.lock() {
            *guard = callback.map(|cb| (cb, user_data as usize));
        }
    })
}

/// Retrieves a setting value from SQLite storage by key.
///
/// # Safety
/// Pointer arguments must be valid.
#[no_mangle]
pub unsafe extern "C" fn df_setting_get(
    handle: DfEngineHandle,
    key: *const c_char,
    out_buf: *mut c_char,
    out_size: u32,
) -> c_int {
    ffi_guard!(DF_ERR_PANIC, {
        if handle.is_null() || key.is_null() || out_buf.is_null() || out_size == 0 {
            return DF_ERR_NULL_PTR;
        }
        let ctx = &*(handle as *const EngineContext);
        let key_str = match CStr::from_ptr(key).to_str() {
            Ok(s) => s,
            Err(_) => return DF_ERR_INVALID_UTF8,
        };

        let storage = match ctx.storage.lock() {
            Ok(s) => s,
            Err(_) => return DF_ERR_ENGINE,
        };

        let val = match storage.get_setting_or_default(key_str) {
            Ok(v) => v,
            Err(_) => return DF_ERR_NOT_FOUND,
        };

        let c_val = match CString::new(val) {
            Ok(s) => s,
            Err(_) => return DF_ERR_ENGINE,
        };
        let bytes = c_val.as_bytes_with_nul();
        if bytes.len() > out_size as usize {
            return DF_ERR_ENGINE;
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr() as *const c_char, out_buf, bytes.len());
        DF_OK
    })
}

/// Sets a setting value in SQLite storage and notifies listeners.
///
/// # Safety
/// Pointer arguments must be valid.
#[no_mangle]
pub unsafe extern "C" fn df_setting_set(
    handle: DfEngineHandle,
    key: *const c_char,
    value: *const c_char,
) -> c_int {
    ffi_guard!(DF_ERR_PANIC, {
        if handle.is_null() || key.is_null() || value.is_null() {
            return DF_ERR_NULL_PTR;
        }
        let ctx = &*(handle as *const EngineContext);
        let key_str = match CStr::from_ptr(key).to_str() {
            Ok(s) => s,
            Err(_) => return DF_ERR_INVALID_UTF8,
        };
        let val_str = match CStr::from_ptr(value).to_str() {
            Ok(s) => s,
            Err(_) => return DF_ERR_INVALID_UTF8,
        };

        // Validate, normalise to the canonical key, persist, then apply the whole typed view.
        let (canon, stored, settings) = {
            let storage = match ctx.storage.lock() {
                Ok(s) => s,
                Err(_) => return DF_ERR_ENGINE,
            };
            let (canon, stored) = match storage.set_typed_setting(key_str, val_str) {
                Ok(Ok(kv)) => kv,
                Ok(Err(download_storage::SettingError::UnknownKey(_))) => return DF_ERR_NOT_FOUND,
                Ok(Err(e)) => {
                    tracing::error!("[DownloadForge Settings] {e}");
                    return DF_ERR_ENGINE;
                }
                Err(e) => {
                    tracing::error!("[DownloadForge Settings] persisting failed: {e}");
                    return DF_ERR_ENGINE;
                }
            };
            match storage.get_typed_settings() {
                Ok(t) => (canon, stored, t),
                Err(_) => return DF_ERR_ENGINE,
            }
        };
        let cached_proxy_pw = safe_lock(&ctx.cached_proxy_password).clone();
        apply_settings(&ctx.engine, &settings, cached_proxy_pw.as_deref());

        // Notify with the canonical key and the value as stored.
        if let (Ok(ck), Ok(cv)) = (CString::new(canon), CString::new(stored)) {
            if let Ok(guard) = ctx.settings_callback.lock() {
                if let Some((cb, user_data_raw)) = *guard {
                    cb(ck.as_ptr(), cv.as_ptr(), user_data_raw as *mut c_void);
                }
            }
        }

        DF_OK
    })
}

/// Pushes the engine-relevant settings into the engine (at start-up and after every change).
fn apply_settings(
    engine: &DownloadEngine,
    t: &download_storage::TypedSettings,
    proxy_password: Option<&str>,
) {
    engine.set_global_speed_limit(t.global_speed_limit_kbps);
    if t.max_connections_per_server > 0 {
        engine.set_max_connections_per_host(t.max_connections_per_server as usize);
    }
    engine.set_file_exists_policy(match t.file_exists_policy.as_str() {
        "overwrite" => download_files::FileExistsPolicy::Overwrite,
        "ask" => download_files::FileExistsPolicy::Ask,
        _ => download_files::FileExistsPolicy::Rename,
    });
    engine.set_idle_timeout(std::time::Duration::from_secs(u64::from(
        t.timeout_seconds.max(1),
    )));
    engine.set_max_retries(t.max_retries);
    engine.set_post_download_config(download_core::hooks::PostDownloadConfig {
        open_file: t.open_file_on_complete,
        open_folder: t.open_folder_on_complete,
        antivirus_enabled: t.antivirus_enabled,
        antivirus_command: t.antivirus_command.clone(),
        antivirus_args: t.antivirus_args.clone(),
    });
    // P7-4: every HTTP path (engine segments, probes, HLS, DASH) shares these clients.
    let password = if t.proxy_mode == "manual" && !t.proxy_username.trim().is_empty() {
        proxy_password.map(str::to_string)
    } else {
        None
    };
    let proxy = proxy_from_settings(t, password);
    if let Err(e) = engine.http_client().set_proxy(proxy) {
        tracing::error!("[DownloadForge FFI] proxy settings not applied: {e}");
    }
}

fn migrate_site_passwords(storage: &Storage, secrets: &dyn download_storage::secrets::SecretStore) {
    let Ok(creds) = storage.list_site_credentials() else {
        return;
    };
    for c in creds.into_iter().filter(|c| !c.password.is_empty()) {
        match secrets.set(
            &download_storage::secrets::site_key(&c.pattern),
            &c.password,
        ) {
            Ok(()) => {
                let _ = storage.clear_site_password(&c.pattern);
            }
            Err(e) => {
                // No keyring (e.g. a headless session): keep the password where it is rather
                // than lose it; it moves on the next start with a keyring.
                tracing::warn!(
                    "[DownloadForge FFI] Site Manager passwords stay in the database: {e}"
                );
                return;
            }
        }
    }
}

/// Fills a credential's password from the keyring (or keeps a not-yet-migrated one).
fn with_secret_password(
    secrets: &dyn download_storage::secrets::SecretStore,
    mut c: SiteCredential,
) -> SiteCredential {
    if c.password.is_empty() {
        if let Ok(Some(p)) = secrets.get(&download_storage::secrets::site_key(&c.pattern)) {
            c.password = p;
        }
    }
    c
}

fn proxy_from_settings(
    t: &download_storage::TypedSettings,
    password: Option<String>,
) -> download_http::ProxyConfig {
    download_http::ProxyConfig::from_settings(
        &t.proxy_mode,
        &t.proxy_type,
        &t.proxy_host,
        u64::from(t.proxy_port),
        &t.proxy_username,
        password,
        &t.proxy_bypass,
    )
}

/// Sets the expected cryptographic checksum for a download job.
///
/// # Safety
/// Pointer arguments must be valid.
#[no_mangle]
pub unsafe extern "C" fn df_download_set_expected_checksum(
    handle: DfEngineHandle,
    job_id: *const c_char,
    algorithm: *const c_char,
    expected_hex: *const c_char,
) -> c_int {
    ffi_guard!(DF_ERR_PANIC, {
        if handle.is_null() || job_id.is_null() || algorithm.is_null() || expected_hex.is_null() {
            return DF_ERR_NULL_PTR;
        }
        let ctx = &*(handle as *const EngineContext);
        let id_str = match CStr::from_ptr(job_id).to_str() {
            Ok(s) => s,
            Err(_) => return DF_ERR_INVALID_UTF8,
        };
        let algo_str = match CStr::from_ptr(algorithm).to_str() {
            Ok(s) => s,
            Err(_) => return DF_ERR_INVALID_UTF8,
        };
        let hex_str = match CStr::from_ptr(expected_hex).to_str() {
            Ok(s) => s,
            Err(_) => return DF_ERR_INVALID_UTF8,
        };

        let algo = match download_files::ChecksumAlgorithm::from_str_opt(algo_str) {
            Some(a) => a,
            None => return DF_ERR_ENGINE,
        };

        let expected = download_files::ExpectedChecksum::new(algo, hex_str);
        match ctx
            .runtime
            .block_on(ctx.engine.set_job_checksum(id_str, expected))
        {
            Ok(()) => DF_OK,
            Err(download_core::engine::EngineError::NotFound(_)) => DF_ERR_NOT_FOUND,
            Err(_) => DF_ERR_ENGINE,
        }
    })
}

/// Creates or updates a named queue with a concurrency limit.
///
/// # Safety
/// Pointer arguments must be NULL or valid for the call (strings NUL-terminated, output
/// structs writable); `handle`, when taken, must be a live handle from `df_engine_create`.
#[no_mangle]
pub unsafe extern "C" fn df_queue_create(
    handle: DfEngineHandle,
    name: *const c_char,
    max_simultaneous: u32,
) -> c_int {
    ffi_guard!(DF_ERR_PANIC, {
        if handle.is_null() || name.is_null() {
            return DF_ERR_NULL_PTR;
        }
        let name_str = match CStr::from_ptr(name).to_str() {
            Ok(s) => s,
            Err(_) => return DF_ERR_INVALID_UTF8,
        };
        let ctx = &*(handle as *const EngineContext);
        ctx.scheduler
            .create_or_update_queue(name_str, max_simultaneous as usize);
        persist_queue_config(ctx, name_str);
        DF_OK
    })
}

/// Assigns a download job to a specific named queue.
///
/// # Safety
/// Pointer arguments must be NULL or valid for the call (strings NUL-terminated, output
/// structs writable); `handle`, when taken, must be a live handle from `df_engine_create`.
#[no_mangle]
pub unsafe extern "C" fn df_queue_add_job(
    handle: DfEngineHandle,
    queue_name: *const c_char,
    job_id: *const c_char,
) -> c_int {
    ffi_guard!(DF_ERR_PANIC, {
        if handle.is_null() || queue_name.is_null() || job_id.is_null() {
            return DF_ERR_NULL_PTR;
        }
        let queue_name_str = match CStr::from_ptr(queue_name).to_str() {
            Ok(s) => s,
            Err(_) => return DF_ERR_INVALID_UTF8,
        };
        let job_id_str = match CStr::from_ptr(job_id).to_str() {
            Ok(s) => s,
            Err(_) => return DF_ERR_INVALID_UTF8,
        };
        let ctx = &*(handle as *const EngineContext);
        if !ctx
            .jobs
            .lock()
            .map(|j| j.contains_key(job_id_str))
            .unwrap_or(false)
        {
            return DF_ERR_NOT_FOUND;
        }
        // "Move to queue": the job leaves any other queue. A finished job is listed as completed
        // (a synchronization queue checks those); it is never queued to download again.
        let complete = record_status(ctx, job_id_str).as_deref() == Some("complete");
        match ctx
            .scheduler
            .assign_job(queue_name_str, job_id_str, complete)
        {
            Some((left, next)) => {
                for old in left {
                    persist_queue_items(ctx, &old);
                }
                if let Ok(st) = ctx.storage.lock() {
                    let _ = st.set_job_overrides(job_id_str, None, None, Some(queue_name_str));
                }
                start_queued(&ctx.shared, ctx.runtime.handle(), queue_name_str, next);
                DF_OK
            }
            None => DF_ERR_NOT_FOUND,
        }
    })
}

/// Starts processing downloads in a named queue.
///
/// # Safety
/// Pointer arguments must be NULL or valid for the call (strings NUL-terminated, output
/// structs writable); `handle`, when taken, must be a live handle from `df_engine_create`.
#[no_mangle]
pub unsafe extern "C" fn df_queue_start(
    handle: DfEngineHandle,
    queue_name: *const c_char,
) -> c_int {
    ffi_guard!(DF_ERR_PANIC, {
        if handle.is_null() || queue_name.is_null() {
            return DF_ERR_NULL_PTR;
        }
        let queue_name_str = match CStr::from_ptr(queue_name).to_str() {
            Ok(s) => s,
            Err(_) => return DF_ERR_INVALID_UTF8,
        };
        let ctx = &*(handle as *const EngineContext);
        let jobs_to_start = ctx.scheduler.start_queue(queue_name_str);
        persist_queue_config(ctx, queue_name_str);
        start_queued(
            &ctx.shared,
            ctx.runtime.handle(),
            queue_name_str,
            jobs_to_start,
        );
        DF_OK
    })
}

/// Pauses a named download queue.
///
/// # Safety
/// Pointer arguments must be NULL or valid for the call (strings NUL-terminated, output
/// structs writable); `handle`, when taken, must be a live handle from `df_engine_create`.
#[no_mangle]
pub unsafe extern "C" fn df_queue_stop(handle: DfEngineHandle, queue_name: *const c_char) -> c_int {
    ffi_guard!(DF_ERR_PANIC, {
        if handle.is_null() || queue_name.is_null() {
            return DF_ERR_NULL_PTR;
        }
        let queue_name_str = match CStr::from_ptr(queue_name).to_str() {
            Ok(s) => s,
            Err(_) => return DF_ERR_INVALID_UTF8,
        };
        let ctx = &*(handle as *const EngineContext);
        // Running jobs are paused and wait at the front of the queue for the next start.
        let running = ctx.scheduler.stop_queue(queue_name_str);
        pause_jobs(ctx, &running);
        persist_queue_items(ctx, queue_name_str);
        persist_queue_config(ctx, queue_name_str);
        DF_OK
    })
}

/// Registers a callback invoked when a queue drains all jobs.
///
/// # Safety
/// `handle` must be a live engine handle.
#[no_mangle]
pub unsafe extern "C" fn df_set_queue_finished_callback(
    handle: DfEngineHandle,
    callback: Option<DfQueueFinishedCallback>,
    user_data: *mut c_void,
) -> c_int {
    ffi_guard!(DF_ERR_PANIC, {
        if handle.is_null() {
            return DF_ERR_NULL_PTR;
        }
        let ctx = &*(handle as *const EngineContext);
        let mut cb = safe_lock(&ctx.queue_finished_callback);
        *cb = callback.map(|f| (f, user_data as usize));
        DF_OK
    })
}

/// Removes a download job from a queue.
///
/// # Safety
/// `handle`, `queue_name`, and `job_id` must be valid.
#[no_mangle]
pub unsafe extern "C" fn df_queue_remove_job(
    handle: DfEngineHandle,
    queue_name: *const c_char,
    job_id: *const c_char,
) -> c_int {
    ffi_guard!(DF_ERR_PANIC, {
        if handle.is_null() || queue_name.is_null() || job_id.is_null() {
            return DF_ERR_NULL_PTR;
        }
        let q_str = match CStr::from_ptr(queue_name).to_str() {
            Ok(s) => s,
            Err(_) => return DF_ERR_INVALID_UTF8,
        };
        let job_str = match CStr::from_ptr(job_id).to_str() {
            Ok(s) => s,
            Err(_) => return DF_ERR_INVALID_UTF8,
        };
        let ctx = &*(handle as *const EngineContext);
        if ctx.scheduler.remove_from_queue(q_str, job_str) {
            if let Ok(st) = ctx.storage.lock() {
                if let Some(items) = ctx.scheduler.get_all_jobs(q_str) {
                    let _ = st.save_queue_items(q_str, &items);
                }
                let _ = st.set_job_overrides(job_str, None, None, Some(""));
            }
            DF_OK
        } else {
            DF_ERR_NOT_FOUND
        }
    })
}

/// Reorders a pending download job within a queue.
///
/// # Safety
/// `handle`, `queue_name`, and `job_id` must be valid.
#[no_mangle]
pub unsafe extern "C" fn df_queue_reorder_job(
    handle: DfEngineHandle,
    queue_name: *const c_char,
    job_id: *const c_char,
    new_position: u32,
) -> c_int {
    ffi_guard!(DF_ERR_PANIC, {
        if handle.is_null() || queue_name.is_null() || job_id.is_null() {
            return DF_ERR_NULL_PTR;
        }
        let q_str = match CStr::from_ptr(queue_name).to_str() {
            Ok(s) => s,
            Err(_) => return DF_ERR_INVALID_UTF8,
        };
        let job_str = match CStr::from_ptr(job_id).to_str() {
            Ok(s) => s,
            Err(_) => return DF_ERR_INVALID_UTF8,
        };
        let ctx = &*(handle as *const EngineContext);
        if ctx
            .scheduler
            .reorder_queue_item(q_str, job_str, new_position as usize)
        {
            if let Ok(st) = ctx.storage.lock() {
                if let Some(items) = ctx.scheduler.get_all_jobs(q_str) {
                    let _ = st.save_queue_items(q_str, &items);
                }
            }
            DF_OK
        } else {
            DF_ERR_NOT_FOUND
        }
    })
}

/// Configures schedule triggers and post-completion power actions for a queue.
///
/// # Safety
/// Pointer arguments must be NULL or valid for the call (strings NUL-terminated, output
/// structs writable); `handle`, when taken, must be a live handle from `df_engine_create`.
#[no_mangle]
pub unsafe extern "C" fn df_queue_configure_schedule(
    handle: DfEngineHandle,
    queue_name: *const c_char,
    start_at_sec: u64,
    stop_at_sec: u64,
    power_action: c_int,
) -> c_int {
    ffi_guard!(DF_ERR_PANIC, {
        if handle.is_null() || queue_name.is_null() {
            return DF_ERR_NULL_PTR;
        }
        let queue_name_str = match CStr::from_ptr(queue_name).to_str() {
            Ok(s) => s,
            Err(_) => return DF_ERR_INVALID_UTF8,
        };
        let action = PowerAction::from_u32(power_action as u32);
        let start_opt = if start_at_sec > 0 {
            Some(start_at_sec)
        } else {
            None
        };
        let stop_opt = if stop_at_sec > 0 {
            Some(stop_at_sec)
        } else {
            None
        };

        let ctx = &*(handle as *const EngineContext);
        if ctx
            .scheduler
            .configure_schedule(queue_name_str, start_opt, stop_opt, action)
        {
            DF_OK
        } else {
            DF_ERR_NOT_FOUND
        }
    })
}

/// Configures full schedule parameters for a queue.
///
/// # Safety
/// `handle` and `queue_name` must be valid.
#[no_mangle]
pub unsafe extern "C" fn df_queue_configure_full(
    handle: DfEngineHandle,
    queue_name: *const c_char,
    schedule_type: c_int,
    start_time_secs: u64,
    stop_time_secs: u32,
    days_mask: u32,
    max_simultaneous: u32,
    retry_count: u32,
    power_action: c_int,
) -> c_int {
    ffi_guard!(DF_ERR_PANIC, {
        if handle.is_null() || queue_name.is_null() {
            return DF_ERR_NULL_PTR;
        }
        let q_str = match CStr::from_ptr(queue_name).to_str() {
            Ok(s) => s,
            Err(_) => return DF_ERR_INVALID_UTF8,
        };
        let stype = match schedule_type {
            1 => download_core::scheduler::ScheduleType::Once,
            2 => download_core::scheduler::ScheduleType::Daily,
            3 => download_core::scheduler::ScheduleType::Weekly,
            _ => download_core::scheduler::ScheduleType::Manual,
        };
        let action = PowerAction::from_u32(power_action as u32);
        // DF_TIME_NONE (all bits set) means "not set"; 0 is midnight.
        let start_opt = (start_time_secs != u64::MAX).then_some(start_time_secs);
        let stop_opt = (stop_time_secs != u32::MAX).then_some(stop_time_secs);
        if start_opt
            .is_some_and(|s| stype != download_core::scheduler::ScheduleType::Once && s >= 86400)
            || stop_opt.is_some_and(|s| s >= 86400)
        {
            return DF_ERR_ENGINE;
        }
        let config = download_core::scheduler::QueueScheduleConfig {
            schedule_type: stype,
            start_time_secs: start_opt,
            stop_time_secs: stop_opt,
            days_mask: days_mask as u8,
            max_simultaneous: (max_simultaneous as usize).max(1),
            retry_count_on_failure: retry_count,
            power_action: action,
            is_sync: q_str == "Synchronization queue",
            sync_interval_secs: 300,
        };
        let ctx = &*(handle as *const EngineContext);
        if ctx.scheduler.configure_full_schedule(q_str, config) {
            persist_queue_config(ctx, q_str);
            DF_OK
        } else {
            DF_ERR_NOT_FOUND
        }
    })
}

/// Lists all queues and their configurations from the engine.
///
/// # Safety
/// `handle`, `out_queues`, and `out_count` must be valid writable pointers.
#[no_mangle]
pub unsafe extern "C" fn df_queue_list(
    handle: DfEngineHandle,
    out_queues: *mut *mut DfQueueInfo,
    out_count: *mut u32,
) -> c_int {
    ffi_guard!(DF_ERR_PANIC, {
        if handle.is_null() || out_queues.is_null() || out_count.is_null() {
            return DF_ERR_NULL_PTR;
        }
        let ctx = &*(handle as *const EngineContext);
        let queues = ctx.scheduler.list_queues();
        *out_count = queues.len() as u32;

        if queues.is_empty() {
            *out_queues = std::ptr::null_mut();
            return DF_OK;
        }

        let mut list = Vec::with_capacity(queues.len());
        for q in queues {
            let name_c = CString::new(q.name).unwrap_or_default().into_raw();
            let stype = match q.config.schedule_type {
                download_core::scheduler::ScheduleType::Manual => 0,
                download_core::scheduler::ScheduleType::Once => 1,
                download_core::scheduler::ScheduleType::Daily => 2,
                download_core::scheduler::ScheduleType::Weekly => 3,
            };
            let paction = q.config.power_action.to_u32() as i32;
            list.push(DfQueueInfo {
                name: name_c,
                schedule_type: stype,
                start_time_secs: q.config.start_time_secs.unwrap_or(u64::MAX),
                stop_time_secs: q.config.stop_time_secs.unwrap_or(u32::MAX),
                days_mask: q.config.days_mask as u32,
                max_simultaneous: q.config.max_simultaneous as u32,
                retry_count: q.config.retry_count_on_failure,
                power_action: paction,
                is_running: if q.is_running { 1 } else { 0 },
                queued_count: q.job_queue.len() as u32,
                active_count: q.active_jobs.len() as u32,
                completed_count: q.completed_jobs.len() as u32,
            });
        }

        let mut boxed = list.into_boxed_slice();
        *out_queues = boxed.as_mut_ptr();
        std::mem::forget(boxed);
        DF_OK
    })
}

/// Frees memory allocated by df_queue_list.
///
/// # Safety
/// `queues` must be a pointer returned from `df_queue_list`, or NULL.
#[no_mangle]
pub unsafe extern "C" fn df_queue_list_free(queues: *mut DfQueueInfo, count: u32) {
    ffi_guard!((), {
        if queues.is_null() || count == 0 {
            return;
        }
        let slice = std::slice::from_raw_parts_mut(queues, count as usize);
        for item in slice.iter_mut() {
            if !item.name.is_null() {
                let _ = CString::from_raw(item.name);
                item.name = std::ptr::null_mut();
            }
        }
        let _ = Box::from_raw(slice as *mut [DfQueueInfo]);
    })
}

/// Starts a synchronization check of a queue's finished downloads in the background and returns
/// at once (A5.4). Each changed file (validator or size) is downloaded again over the same file;
/// progress events report it. The engine also runs this every `sync_interval_secs`.
///
/// # Safety
/// `handle` and `queue_name` must be valid.
#[no_mangle]
pub unsafe extern "C" fn df_queue_sync_check(
    handle: DfEngineHandle,
    queue_name: *const c_char,
) -> c_int {
    ffi_guard!(DF_ERR_PANIC, {
        if handle.is_null() || queue_name.is_null() {
            return DF_ERR_NULL_PTR;
        }
        let q_str = match CStr::from_ptr(queue_name).to_str() {
            Ok(s) => s.to_string(),
            Err(_) => return DF_ERR_INVALID_UTF8,
        };
        let ctx = &*(handle as *const EngineContext);
        if ctx.scheduler.get_queue(&q_str).is_none() {
            return DF_ERR_NOT_FOUND;
        }
        let rt = ctx.runtime.handle().clone();
        ctx.runtime
            .spawn(sync_check_queue(Arc::clone(&ctx.shared), rt, q_str));
        DF_OK
    })
}

/// Tells the scheduler the local time zone's current offset from UTC in seconds (DST included).
/// Schedule times are local wall-clock times; the desktop calls this at start-up and every
/// minute so a DST change is picked up.
///
/// # Safety
/// `handle` must be a live engine handle.
#[no_mangle]
pub unsafe extern "C" fn df_scheduler_set_utc_offset(
    handle: DfEngineHandle,
    offset_secs: i32,
) -> c_int {
    ffi_guard!(DF_ERR_PANIC, {
        if handle.is_null() {
            return DF_ERR_NULL_PTR;
        }
        if !(-14 * 3600..=14 * 3600).contains(&offset_secs) {
            return DF_ERR_ENGINE;
        }
        let ctx = &*(handle as *const EngineContext);
        ctx.scheduler.set_utc_offset_secs(offset_secs);
        DF_OK
    })
}

/// Executes a system power action (Shutdown, Sleep, Hibernate, Exit).
///
/// # Safety
/// `handle` must be a valid live engine handle.
#[no_mangle]
pub unsafe extern "C" fn df_power_execute(handle: DfEngineHandle, power_action: c_int) -> c_int {
    ffi_guard!(DF_ERR_PANIC, {
        if handle.is_null() {
            return DF_ERR_NULL_PTR;
        }
        let ctx = &*(handle as *const EngineContext);
        let action = PowerAction::from_u32(power_action as u32);
        if ctx.use_mock_power.load(std::sync::atomic::Ordering::SeqCst) {
            use download_core::power::PowerExecutor;
            let _ = ctx.runtime.block_on(ctx.mock_power.execute(action));
            return DF_OK;
        }
        use download_core::power::PowerExecutor;
        let executor = download_core::power::SystemPowerExecutor;
        match ctx.runtime.block_on(executor.execute(action)) {
            Ok(()) => DF_OK,
            Err(_) => DF_ERR_ENGINE,
        }
    })
}

/// Sets whether power actions run in safe test mock mode.
///
/// # Safety
/// `handle` must be a valid live engine handle.
#[no_mangle]
pub unsafe extern "C" fn df_power_set_test_mode(handle: DfEngineHandle, enabled: c_int) -> c_int {
    ffi_guard!(DF_ERR_PANIC, {
        if handle.is_null() {
            return DF_ERR_NULL_PTR;
        }
        let ctx = &*(handle as *const EngineContext);
        ctx.use_mock_power
            .store(enabled != 0, std::sync::atomic::Ordering::SeqCst);
        DF_OK
    })
}

/// Returns the last intercepted power action in test mode.
///
/// # Safety
/// `handle` must be a valid live engine handle.
#[no_mangle]
pub unsafe extern "C" fn df_power_get_last_test_action(handle: DfEngineHandle) -> c_int {
    ffi_guard!(DF_ERR_PANIC, {
        if handle.is_null() {
            return 0;
        }
        let ctx = &*(handle as *const EngineContext);
        ctx.mock_power
            .last_action()
            .map(|a| a.to_u32() as c_int)
            .unwrap_or(0)
    })
}

/// Losslessly muxes separate video and audio streams using system FFmpeg.
///
/// # Safety
/// Pointer arguments must be NULL or valid for the call (strings NUL-terminated, output
/// structs writable); `handle`, when taken, must be a live handle from `df_engine_create`.
#[no_mangle]
pub unsafe extern "C" fn df_media_mux(
    video_path: *const c_char,
    audio_path: *const c_char,
    output_path: *const c_char,
) -> c_int {
    ffi_guard!(DF_ERR_PANIC, {
        if video_path.is_null() || audio_path.is_null() || output_path.is_null() {
            return DF_ERR_NULL_PTR;
        }
        let v_str = match CStr::from_ptr(video_path).to_str() {
            Ok(s) => s,
            Err(_) => return DF_ERR_INVALID_UTF8,
        };
        let a_str = match CStr::from_ptr(audio_path).to_str() {
            Ok(s) => s,
            Err(_) => return DF_ERR_INVALID_UTF8,
        };
        let o_str = match CStr::from_ptr(output_path).to_str() {
            Ok(s) => s,
            Err(_) => return DF_ERR_INVALID_UTF8,
        };

        match mux_video_and_audio(Path::new(v_str), Path::new(a_str), Path::new(o_str)) {
            Ok(()) => DF_OK,
            Err(_) => DF_ERR_ENGINE,
        }
    })
}

/// Extracts audio track from video and encodes to high-quality MP3.
///
/// # Safety
/// Pointer arguments must be NULL or valid for the call (strings NUL-terminated, output
/// structs writable); `handle`, when taken, must be a live handle from `df_engine_create`.
#[no_mangle]
pub unsafe extern "C" fn df_media_extract_audio(
    input_path: *const c_char,
    output_path: *const c_char,
) -> c_int {
    ffi_guard!(DF_ERR_PANIC, {
        if input_path.is_null() || output_path.is_null() {
            return DF_ERR_NULL_PTR;
        }
        let in_str = match CStr::from_ptr(input_path).to_str() {
            Ok(s) => s,
            Err(_) => return DF_ERR_INVALID_UTF8,
        };
        let out_str = match CStr::from_ptr(output_path).to_str() {
            Ok(s) => s,
            Err(_) => return DF_ERR_INVALID_UTF8,
        };

        match extract_audio_to_mp3(Path::new(in_str), Path::new(out_str)) {
            Ok(()) => DF_OK,
            Err(_) => DF_ERR_ENGINE,
        }
    })
}

// --- Site Credential C-ABI Types & Functions ---

#[repr(C)]
pub struct DfSiteCredential {
    pub pattern: *mut c_char,
    pub username: *mut c_char,
    pub password: *mut c_char,
    pub custom_headers_json: *mut c_char,
    pub allow_unencrypted_http: c_int,
}

pub type DfAsyncOpCallback = unsafe extern "C" fn(user_data: *mut c_void, rc: c_int);

pub type DfSiteCredentialGetCallback =
    unsafe extern "C" fn(user_data: *mut c_void, rc: c_int, cred: *const DfSiteCredential);

/// Saves or updates a site login credential in SQLite (synchronous).
///
/// # Safety
/// Pointer arguments must be NULL or valid for the call (strings NUL-terminated, output
/// structs writable); `handle`, when taken, must be a live handle from `df_engine_create`.
#[no_mangle]
pub unsafe extern "C" fn df_site_credential_save(
    handle: DfEngineHandle,
    pattern: *const c_char,
    username: *const c_char,
    password: *const c_char,
    custom_headers_json: *const c_char,
    allow_unencrypted_http: c_int,
) -> c_int {
    ffi_guard!(DF_ERR_PANIC, {
        if handle.is_null() || pattern.is_null() || username.is_null() || password.is_null() {
            return DF_ERR_NULL_PTR;
        }
        let ctx = &*(handle as *const EngineContext);

        let pat_str = match CStr::from_ptr(pattern).to_str() {
            Ok(s) => s,
            Err(_) => return DF_ERR_INVALID_UTF8,
        };
        let user_str = match CStr::from_ptr(username).to_str() {
            Ok(s) => s,
            Err(_) => return DF_ERR_INVALID_UTF8,
        };
        let pass_str = match CStr::from_ptr(password).to_str() {
            Ok(s) => s,
            Err(_) => return DF_ERR_INVALID_UTF8,
        };
        let headers_json_opt = if !custom_headers_json.is_null() {
            match CStr::from_ptr(custom_headers_json).to_str() {
                Ok(s) => Some(s.to_string()),
                Err(_) => return DF_ERR_INVALID_UTF8,
            }
        } else {
            None
        };

        // P7-5: the password goes to the OS keyring; the database row keeps everything else.
        // Without a keyring the save is refused rather than written in plain text.
        let key = download_storage::secrets::site_key(pat_str);
        let stored = if pass_str.is_empty() {
            ctx.secrets.delete(&key)
        } else {
            ctx.secrets.set(&key, pass_str)
        };
        if let Err(e) = stored {
            tracing::error!("[DownloadForge FFI] Site Manager password not saved: {e}");
            return DF_ERR_ENGINE;
        }
        let cred = SiteCredential {
            pattern: pat_str.to_string(),
            username: user_str.to_string(),
            password: String::new(),
            custom_headers_json: headers_json_opt,
            allow_unencrypted_http: allow_unencrypted_http != 0,
        };

        let storage = safe_lock(&ctx.storage);
        match storage.save_site_credential(&cred) {
            Ok(()) => DF_OK,
            Err(_) => DF_ERR_ENGINE,
        }
    })
}

/// Saves or updates a site login credential asynchronously without blocking the UI thread (P9-0).
///
/// # Safety
/// Pointer arguments must be valid for the duration of the call.
#[no_mangle]
pub unsafe extern "C" fn df_site_credential_save_async(
    handle: DfEngineHandle,
    pattern: *const c_char,
    username: *const c_char,
    password: *const c_char,
    custom_headers_json: *const c_char,
    allow_unencrypted_http: c_int,
    cb: Option<DfAsyncOpCallback>,
    user_data: *mut c_void,
) -> c_int {
    ffi_guard!(DF_ERR_PANIC, {
        if handle.is_null() || pattern.is_null() || username.is_null() || password.is_null() {
            return DF_ERR_NULL_PTR;
        }
        let ctx = &*(handle as *const EngineContext);

        let pat_str = match CStr::from_ptr(pattern).to_str() {
            Ok(s) => s.to_string(),
            Err(_) => return DF_ERR_INVALID_UTF8,
        };
        let user_str = match CStr::from_ptr(username).to_str() {
            Ok(s) => s.to_string(),
            Err(_) => return DF_ERR_INVALID_UTF8,
        };
        let pass_str = match CStr::from_ptr(password).to_str() {
            Ok(s) => s.to_string(),
            Err(_) => return DF_ERR_INVALID_UTF8,
        };
        let headers_json_opt = if !custom_headers_json.is_null() {
            match CStr::from_ptr(custom_headers_json).to_str() {
                Ok(s) => Some(s.to_string()),
                Err(_) => return DF_ERR_INVALID_UTF8,
            }
        } else {
            None
        };

        let secrets = Arc::clone(&ctx.secrets);
        let storage = Arc::clone(&ctx.storage);
        let user_data_raw = user_data as usize;

        // Keyring and SQLite calls block: the blocking pool, never an async worker.
        ctx.runtime.spawn_blocking(move || {
            let key = download_storage::secrets::site_key(&pat_str);
            let stored = if pass_str.is_empty() {
                secrets.delete(&key)
            } else {
                secrets.set(&key, &pass_str)
            };
            let rc = if stored.is_err() {
                DF_ERR_ENGINE
            } else {
                let cred = SiteCredential {
                    pattern: pat_str,
                    username: user_str,
                    password: String::new(),
                    custom_headers_json: headers_json_opt,
                    allow_unencrypted_http: allow_unencrypted_http != 0,
                };
                match safe_lock(&storage).save_site_credential(&cred) {
                    Ok(()) => DF_OK,
                    Err(_) => DF_ERR_ENGINE,
                }
            };
            if let Some(cb_fn) = cb {
                unsafe { cb_fn(user_data_raw as *mut c_void, rc) };
            }
        });

        DF_OK
    })
}

/// Retrieves credentials matching a specific hostname (exact or wildcard).
///
/// # Safety
/// Pointer arguments must be NULL or valid for the call (strings NUL-terminated, output
/// structs writable); `handle`, when taken, must be a live handle from `df_engine_create`.
#[no_mangle]
pub unsafe extern "C" fn df_site_credential_get(
    handle: DfEngineHandle,
    host: *const c_char,
    out_cred: *mut DfSiteCredential,
) -> c_int {
    ffi_guard!(DF_ERR_PANIC, {
        if handle.is_null() || host.is_null() || out_cred.is_null() {
            return DF_ERR_NULL_PTR;
        }
        let ctx = &*(handle as *const EngineContext);

        let host_str = match CStr::from_ptr(host).to_str() {
            Ok(s) => s,
            Err(_) => return DF_ERR_INVALID_UTF8,
        };

        let found = safe_lock(&ctx.storage).find_credential_for_host(host_str);
        match found {
            Ok(Some(cred)) => {
                let cred = with_secret_password(ctx.secrets.as_ref(), cred);
                let pat = CString::new(cred.pattern).unwrap_or_default().into_raw();
                let user = CString::new(cred.username).unwrap_or_default().into_raw();
                let pass = CString::new(cred.password).unwrap_or_default().into_raw();
                let headers = cred
                    .custom_headers_json
                    .map(|h| CString::new(h).unwrap_or_default().into_raw())
                    .unwrap_or(std::ptr::null_mut());

                (*out_cred).pattern = pat;
                (*out_cred).username = user;
                (*out_cred).password = pass;
                (*out_cred).custom_headers_json = headers;
                (*out_cred).allow_unencrypted_http =
                    if cred.allow_unencrypted_http { 1 } else { 0 };
                DF_OK
            }
            Ok(None) => DF_ERR_NOT_FOUND,
            Err(_) => DF_ERR_ENGINE,
        }
    })
}

/// Retrieves credentials matching a specific hostname asynchronously (P9-0).
///
/// # Safety
/// `handle` and `host` must be valid; `cb` is called with a pointer to a temporary
/// `DfSiteCredential` that is automatically freed once `cb` returns.
#[no_mangle]
pub unsafe extern "C" fn df_site_credential_get_async(
    handle: DfEngineHandle,
    host: *const c_char,
    cb: Option<DfSiteCredentialGetCallback>,
    user_data: *mut c_void,
) -> c_int {
    ffi_guard!(DF_ERR_PANIC, {
        if handle.is_null() || host.is_null() {
            return DF_ERR_NULL_PTR;
        }
        let ctx = &*(handle as *const EngineContext);

        let host_str = match CStr::from_ptr(host).to_str() {
            Ok(s) => s.to_string(),
            Err(_) => return DF_ERR_INVALID_UTF8,
        };

        let secrets = Arc::clone(&ctx.secrets);
        let storage = Arc::clone(&ctx.storage);
        let user_data_raw = user_data as usize;

        // Keyring and SQLite calls block: the blocking pool, never an async worker.
        ctx.runtime.spawn_blocking(move || {
            let found = safe_lock(&storage).find_credential_for_host(&host_str);
            match found {
                Ok(Some(cred)) => {
                    let cred = with_secret_password(secrets.as_ref(), cred);
                    let pat = CString::new(cred.pattern).unwrap_or_default().into_raw();
                    let user = CString::new(cred.username).unwrap_or_default().into_raw();
                    let pass = CString::new(cred.password).unwrap_or_default().into_raw();
                    let headers = cred
                        .custom_headers_json
                        .map(|h| CString::new(h).unwrap_or_default().into_raw())
                        .unwrap_or(std::ptr::null_mut());
                    let mut c = DfSiteCredential {
                        pattern: pat,
                        username: user,
                        password: pass,
                        custom_headers_json: headers,
                        allow_unencrypted_http: if cred.allow_unencrypted_http { 1 } else { 0 },
                    };
                    if let Some(cb_fn) = cb {
                        unsafe { cb_fn(user_data_raw as *mut c_void, DF_OK, &c) };
                    }
                    unsafe { df_site_credential_free(&mut c) };
                }
                Ok(None) => {
                    if let Some(cb_fn) = cb {
                        unsafe {
                            cb_fn(
                                user_data_raw as *mut c_void,
                                DF_ERR_NOT_FOUND,
                                std::ptr::null(),
                            )
                        };
                    }
                }
                Err(_) => {
                    if let Some(cb_fn) = cb {
                        unsafe {
                            cb_fn(
                                user_data_raw as *mut c_void,
                                DF_ERR_ENGINE,
                                std::ptr::null(),
                            )
                        };
                    }
                }
            }
        });

        DF_OK
    })
}

/// Deletes a site login credential by pattern.
///
/// # Safety
/// Pointer arguments must be NULL or valid for the call (strings NUL-terminated, output
/// structs writable); `handle`, when taken, must be a live handle from `df_engine_create`.
#[no_mangle]
pub unsafe extern "C" fn df_site_credential_delete(
    handle: DfEngineHandle,
    pattern: *const c_char,
) -> c_int {
    ffi_guard!(DF_ERR_PANIC, {
        if handle.is_null() || pattern.is_null() {
            return DF_ERR_NULL_PTR;
        }
        let ctx = &*(handle as *const EngineContext);

        let pat_str = match CStr::from_ptr(pattern).to_str() {
            Ok(s) => s,
            Err(_) => return DF_ERR_INVALID_UTF8,
        };

        let _ = ctx
            .secrets
            .delete(&download_storage::secrets::site_key(pat_str));
        let storage = safe_lock(&ctx.storage);
        match storage.delete_site_credential(pat_str) {
            Ok(true) => DF_OK,
            Ok(false) => DF_ERR_NOT_FOUND,
            Err(_) => DF_ERR_ENGINE,
        }
    })
}

/// Deletes a site login credential by pattern asynchronously (P9-0).
///
/// # Safety
/// Pointer arguments must be valid for the duration of the call.
#[no_mangle]
pub unsafe extern "C" fn df_site_credential_delete_async(
    handle: DfEngineHandle,
    pattern: *const c_char,
    cb: Option<DfAsyncOpCallback>,
    user_data: *mut c_void,
) -> c_int {
    ffi_guard!(DF_ERR_PANIC, {
        if handle.is_null() || pattern.is_null() {
            return DF_ERR_NULL_PTR;
        }
        let ctx = &*(handle as *const EngineContext);

        let pat_str = match CStr::from_ptr(pattern).to_str() {
            Ok(s) => s.to_string(),
            Err(_) => return DF_ERR_INVALID_UTF8,
        };

        let secrets = Arc::clone(&ctx.secrets);
        let storage = Arc::clone(&ctx.storage);
        let user_data_raw = user_data as usize;

        // Keyring and SQLite calls block: the blocking pool, never an async worker.
        ctx.runtime.spawn_blocking(move || {
            let key = download_storage::secrets::site_key(&pat_str);
            let _ = secrets.delete(&key);
            let rc = match safe_lock(&storage).delete_site_credential(&pat_str) {
                Ok(true) => DF_OK,
                Ok(false) => DF_ERR_NOT_FOUND,
                Err(_) => DF_ERR_ENGINE,
            };
            if let Some(cb_fn) = cb {
                unsafe { cb_fn(user_data_raw as *mut c_void, rc) };
            }
        });

        DF_OK
    })
}

/// Converts the job's file when it completes (P7-7): `format` is "mp3" or "m4a" (`kbps`
/// 32..=320, 0 = 192), "mkv"/"mp4" (remux, streams copied) or "srt" (WebVTT subtitles); NULL
/// or "" removes a pending conversion. `title` (may be NULL) is written as the title tag. The
/// job's Complete event reports the converted file. Survives a restart.
///
/// # Safety
/// `handle` must be a live engine handle; strings NULL or NUL-terminated.
#[no_mangle]
pub unsafe extern "C" fn df_download_set_conversion(
    handle: DfEngineHandle,
    job_id: *const c_char,
    format: *const c_char,
    kbps: u32,
    title: *const c_char,
) -> c_int {
    ffi_guard!(DF_ERR_PANIC, {
        if handle.is_null() || job_id.is_null() {
            return DF_ERR_NULL_PTR;
        }
        let (id, fmt, title) = match (req_str(job_id), opt_str(format), opt_str(title)) {
            (Ok(i), Ok(f), Ok(t)) => (i, f.unwrap_or("").trim(), t),
            _ => return DF_ERR_INVALID_UTF8,
        };
        let ctx = &*(handle as *const EngineContext);
        if !ctx.jobs.lock().map(|j| j.contains_key(id)).unwrap_or(false) {
            return DF_ERR_NOT_FOUND;
        }
        if fmt.is_empty() {
            if let Ok(mut m) = ctx.conversions.lock() {
                m.remove(id);
            }
            return match ctx.storage.lock().map(|s| s.set_conversion(id, None)) {
                Ok(Ok(())) => DF_OK,
                _ => DF_ERR_ENGINE,
            };
        }
        let Some(target) = download_core::convert::ConvertTarget::parse(fmt, kbps) else {
            return DF_ERR_ENGINE;
        };
        let (f, k) = target.as_setting();
        if let Ok(mut m) = ctx.conversions.lock() {
            m.insert(id.to_string(), (target, title.map(str::to_string)));
        }
        // Saved now if the job's record exists; a job still probing saves it when the probe ends
        // (`persist_job_overrides`), so it survives a restart either way.
        if let Ok(st) = ctx.storage.lock() {
            let exists = st.get_download(id).ok().flatten().is_some();
            if exists && st.set_conversion(id, Some((&f, k, title))).is_err() {
                return DF_ERR_ENGINE;
            }
        }
        DF_OK
    })
}

/// Writes the conversion pending for a job ("mp3", "m4a", "srt", ...) into `out` (P7-7).
/// Returns DF_OK, or DF_ERR_NOT_FOUND when there is none.
///
/// # Safety
/// `handle` must be a live engine handle; `job_id` NUL-terminated; `out` holds `out_size` bytes.
#[no_mangle]
pub unsafe extern "C" fn df_download_get_conversion(
    handle: DfEngineHandle,
    job_id: *const c_char,
    out: *mut c_char,
    out_size: u32,
) -> c_int {
    ffi_guard!(DF_ERR_PANIC, {
        if handle.is_null() || job_id.is_null() || out.is_null() {
            return DF_ERR_NULL_PTR;
        }
        let id = match req_str(job_id) {
            Ok(s) => s,
            Err(e) => return e,
        };
        let ctx = &*(handle as *const EngineContext);
        let found = ctx
            .conversions
            .lock()
            .ok()
            .and_then(|m| m.get(id).map(|(t, _)| t.as_setting().0));
        match found {
            Some(f) => {
                write_job_id(&f, out, out_size);
                DF_OK
            }
            None => DF_ERR_NOT_FOUND,
        }
    })
}

/// Adds a BitTorrent download (P7-10): `source` is a `magnet:?` link or a local `.torrent`
/// file. Only in builds with the `torrent` feature does it run; otherwise the job ends with
/// TORRENT_UNSUPPORTED. The session never listens for incoming connections.
///
/// # Safety
/// Strings must be NUL-terminated; `out_job_id` must hold `out_job_id_size` bytes.
#[no_mangle]
pub unsafe extern "C" fn df_download_add_torrent(
    handle: DfEngineHandle,
    source: *const c_char,
    destination_dir: *const c_char,
    out_job_id: *mut c_char,
    out_job_id_size: u32,
) -> c_int {
    ffi_guard!(DF_ERR_PANIC, {
        if handle.is_null() || source.is_null() || destination_dir.is_null() {
            return DF_ERR_NULL_PTR;
        }
        let (src, dir) = match (req_str(source), req_str(destination_dir)) {
            (Ok(s), Ok(d)) => (s.trim(), d),
            _ => return DF_ERR_INVALID_UTF8,
        };
        let ctx = &*(handle as *const EngineContext);
        match add_torrent(ctx, src, dir) {
            Ok(id) => {
                write_job_id(&id, out_job_id, out_job_id_size);
                DF_OK
            }
            Err(rc) => rc,
        }
    })
}

/// 1 when this build downloads torrents (`torrent` feature), else 0.
#[no_mangle]
pub extern "C" fn df_torrent_supported() -> c_int {
    ffi_guard!(DF_ERR_PANIC, { c_int::from(cfg!(feature = "torrent")) })
}

/// Writes the path of the yt-dlp that resolver jobs would use (setting `ytdlp.path`, else
/// `yt-dlp` on PATH) into `out` (P7-6). Only looks for the file; does not run it.
/// Returns DF_OK, or DF_ERR_NOT_FOUND when there is none.
///
/// # Safety
/// `handle` must be a live engine handle; `out` must hold `out_size` bytes.
#[no_mangle]
pub unsafe extern "C" fn df_ytdlp_find(
    handle: DfEngineHandle,
    out: *mut c_char,
    out_size: u32,
) -> c_int {
    ffi_guard!(DF_ERR_PANIC, {
        if handle.is_null() || out.is_null() {
            return DF_ERR_NULL_PTR;
        }
        let ctx = &*(handle as *const EngineContext);
        let configured = ctx
            .storage
            .lock()
            .ok()
            .and_then(|s| s.get_setting_or_default("ytdlp.path").ok())
            .unwrap_or_default();
        let configured = (!configured.trim().is_empty()).then(|| PathBuf::from(configured.trim()));
        match download_ytdlp::find(configured.as_deref()) {
            Some(p) => {
                write_job_id(&p.to_string_lossy(), out, out_size);
                DF_OK
            }
            None => DF_ERR_NOT_FOUND,
        }
    })
}

/// Adds a download from a web page resolved with yt-dlp ("extended site support", P7-6,
/// ADR-0004). Returns at once; the job resolves in the background (status PROBING, then QUEUED
/// or ERROR with YTDLP_MISSING / RESOLVE_FAILED) and becomes a normal or video+audio download.
/// `headers_json` non-NULL marks a browser origin (public_only, A5.15).
///
/// # Safety
/// String arguments must be NULL or NUL-terminated; `out_job_id` must hold `out_job_id_size`.
#[no_mangle]
pub unsafe extern "C" fn df_download_add_resolved(
    handle: DfEngineHandle,
    page_url: *const c_char,
    filename: *const c_char,
    destination_dir: *const c_char,
    connections: u32,
    headers_json: *const c_char,
    out_job_id: *mut c_char,
    out_job_id_size: u32,
) -> c_int {
    df_download_add_resolved_with_format(
        handle,
        page_url,
        filename,
        destination_dir,
        connections,
        headers_json,
        std::ptr::null(),
        out_job_id,
        out_job_id_size,
    )
}

/// Adds a download from a web page resolved with yt-dlp using an explicit format selector (P12-0).
/// `format` may be NULL or empty for default best quality.
///
/// # Safety
/// String arguments must be NULL or NUL-terminated; `out_job_id` must hold `out_job_id_size`.
#[no_mangle]
pub unsafe extern "C" fn df_download_add_resolved_with_format(
    handle: DfEngineHandle,
    page_url: *const c_char,
    filename: *const c_char,
    destination_dir: *const c_char,
    connections: u32,
    headers_json: *const c_char,
    format: *const c_char,
    out_job_id: *mut c_char,
    out_job_id_size: u32,
) -> c_int {
    ffi_guard!(DF_ERR_PANIC, {
        if handle.is_null() || page_url.is_null() || destination_dir.is_null() {
            return DF_ERR_NULL_PTR;
        }
        let (page, name, dir) = match (
            req_str(page_url),
            opt_str(filename),
            req_str(destination_dir),
        ) {
            (Ok(u), Ok(f), Ok(d)) => (u.trim(), f.unwrap_or("").trim(), d),
            _ => return DF_ERR_INVALID_UTF8,
        };
        let resolved_format = match opt_str(format) {
            Ok(Some(fmt)) => {
                let trimmed = fmt.trim();
                if trimmed.is_empty() {
                    None
                } else {
                    Some(trimmed.to_string())
                }
            }
            Ok(None) => None,
            Err(_) => return DF_ERR_INVALID_UTF8,
        };
        if !(page.starts_with("http://") || page.starts_with("https://")) {
            return DF_ERR_ENGINE;
        }
        let ctx = &*(handle as *const EngineContext);
        let auth = parse_auth_from_headers_json(page, headers_json);
        let public_only = !headers_json.is_null();
        let spec = ResolveSpec {
            dir: PathBuf::from(dir),
            filename: if name.is_empty() {
                String::new()
            } else {
                download_files::sanitize_filename(name)
            },
            connections: connections.clamp(1, 32) as usize,
            public_only,
            headers: auth.map(|a| a.custom_headers).unwrap_or_default(),
            format: resolved_format,
        };
        let job_id = Uuid::new_v4().to_string();
        let rec = download_storage::DownloadRecord {
            id: job_id.clone(),
            kind: download_storage::DownloadKind::Plain,
            parent_id: None,
            url: page.to_string(),
            filename: spec.filename.clone(),
            directory: dir.to_string(),
            category: "Video".to_string(),
            connections: spec.connections as u32,
            total_bytes: None,
            status: "probing".to_string(),
            validator: None,
            ranges: true,
            safe_headers_json: String::new(),
            public_only,
            error_code: None,
            error_message: None,
            final_path: None,
            created_at: iso8601_now(),
            updated_at: iso8601_now(),
            completed_at: None,
            speed_limit: 0,
            file_exists_policy: None,
            queue_name: None,
        };
        {
            let Ok(storage) = ctx.storage.lock() else {
                return DF_ERR_ENGINE;
            };
            if storage.upsert_download(&rec).is_err()
                || storage
                    .set_resolved_source(&job_id, page, spec.format.as_deref())
                    .is_err()
            {
                return DF_ERR_ENGINE;
            }
        }
        register(ctx, &job_id, JobKind::Resolve(spec), Phase::Preparing);
        spawn_prepare(
            Arc::clone(&ctx.shared),
            ctx.runtime.handle(),
            job_id.clone(),
        );
        write_job_id(&job_id, out_job_id, out_job_id_size);
        DF_OK
    })
}

pub type DfPlaylistResolveCb = Option<
    unsafe extern "C" fn(status_code: c_int, result_json: *const c_char, user_data: *mut c_void),
>;

#[derive(serde::Deserialize)]
pub struct PlaylistBatchEntryReq {
    pub id: String,
    pub url: String,
    pub title: String,
    #[serde(default)]
    pub filename: Option<String>,
    pub index: usize,
}

#[derive(serde::Deserialize)]
pub struct PlaylistBatchReq {
    #[serde(default)]
    pub playlist_title: Option<String>,
    #[serde(default)]
    pub queue_name: Option<String>,
    pub destination_dir: String,
    #[serde(default)]
    pub quality_rule: String,
    #[serde(default = "default_batch_numbering")]
    pub number_files: bool,
    pub entries: Vec<PlaylistBatchEntryReq>,
}

fn default_batch_numbering() -> bool {
    true
}

/// Resolves a playlist or channel URL into flat entries asynchronously (P12F-1).
///
/// # Safety
/// String pointers must be NULL or NUL-terminated; handle must be valid.
#[no_mangle]
pub unsafe extern "C" fn df_playlist_resolve(
    handle: DfEngineHandle,
    page_url: *const c_char,
    headers_json: *const c_char,
    cb: DfPlaylistResolveCb,
    user_data: *mut c_void,
) -> c_int {
    ffi_guard!(DF_ERR_PANIC, {
        if handle.is_null() || page_url.is_null() {
            return DF_ERR_NULL_PTR;
        }
        let url_str = match req_str(page_url) {
            Ok(u) => u.trim().to_string(),
            Err(e) => return e,
        };
        if !(url_str.starts_with("http://") || url_str.starts_with("https://")) {
            return DF_ERR_ENGINE;
        }
        let public_only = !headers_json.is_null();
        let ctx = &*(handle as *const EngineContext);
        let shared = Arc::clone(&ctx.shared);
        let user_ptr = user_data as usize;

        ctx.runtime.spawn(async move {
            if public_only {
                if let Ok(parsed) = url::Url::parse(&url_str) {
                    if let Err(e) = shared.http_client.check_public(&parsed).await {
                        if let Some(callback) = cb {
                            let err_msg = CString::new(format!("Blocked by policy: {e}")).unwrap();
                            callback(DF_ERR_ENGINE, err_msg.as_ptr(), user_ptr as *mut c_void);
                        }
                        return;
                    }
                }
            }
            let configured = shared
                .storage
                .lock()
                .ok()
                .and_then(|s| s.get_setting_or_default("ytdlp.path").ok())
                .unwrap_or_default();
            let configured =
                (!configured.trim().is_empty()).then(|| PathBuf::from(configured.trim()));
            let Some(bin) = download_ytdlp::find(configured.as_deref()) else {
                if let Some(callback) = cb {
                    let err_msg = CString::new("yt-dlp is not installed").unwrap();
                    callback(DF_ERR_NOT_FOUND, err_msg.as_ptr(), user_ptr as *mut c_void);
                }
                return;
            };

            let proxy = shared.http_client.proxy();
            let proxy_url = proxy.proxy_url();
            let res = download_ytdlp::resolve_playlist_with_proxy(
                &bin,
                &url_str,
                proxy_url.as_deref(),
                Some(5000),
                std::time::Duration::from_secs(120),
            )
            .await;

            if let Some(callback) = cb {
                match res {
                    Ok(pl) => {
                        let json = serde_json::to_string(&pl).unwrap_or_default();
                        let json_c = CString::new(json).unwrap();
                        callback(DF_OK, json_c.as_ptr(), user_ptr as *mut c_void);
                    }
                    Err(e) => {
                        let err_c = CString::new(e.to_string()).unwrap();
                        callback(DF_ERR_ENGINE, err_c.as_ptr(), user_ptr as *mut c_void);
                    }
                }
            }
        });

        DF_OK
    })
}

/// Asynchronously adds a playlist batch of download jobs into a dedicated queue (P12F-1).
///
/// # Safety
/// String pointers must be NULL or NUL-terminated; handle must be valid; out_batch_id writable.
#[no_mangle]
pub unsafe extern "C" fn df_download_add_playlist_batch(
    handle: DfEngineHandle,
    batch_json: *const c_char,
    headers_json: *const c_char,
    out_batch_id: *mut c_char,
    out_batch_id_size: u32,
) -> c_int {
    ffi_guard!(DF_ERR_PANIC, {
        if handle.is_null() || batch_json.is_null() {
            return DF_ERR_NULL_PTR;
        }
        let batch_str = match req_str(batch_json) {
            Ok(s) => s,
            Err(e) => return e,
        };
        let req: PlaylistBatchReq = match serde_json::from_str(batch_str) {
            Ok(r) => r,
            Err(e) => {
                tracing::warn!(
                    "[download-ffi] Failed to parse playlist batch JSON: {:?}",
                    e
                );
                return DF_ERR_INVALID_UTF8;
            }
        };
        if req.entries.is_empty() {
            return DF_OK;
        }
        // The app never picks a quality on its own (2026-11-13): no rule, no batch.
        if req.quality_rule.trim().is_empty() {
            return DF_ERR_ENGINE;
        }

        let ctx = &*(handle as *const EngineContext);
        let public_only = !headers_json.is_null();
        let dest_dir = PathBuf::from(&req.destination_dir);
        let _ = std::fs::create_dir_all(&dest_dir);

        let q_name = req
            .queue_name
            .filter(|q| !q.trim().is_empty())
            .or_else(|| req.playlist_title.clone().filter(|t| !t.trim().is_empty()))
            .unwrap_or_else(|| "Playlist".to_string());

        // A new playlist queue runs one entry at a time, in order; a queue the user already has
        // keeps its own limit.
        if ctx.scheduler.get_queue(&q_name).is_none() {
            ctx.scheduler.create_or_update_queue(&q_name, 1);
            persist_queue_config(ctx, &q_name);
        }

        let format_selector = download_ytdlp::format_selector_for_quality_rule(&req.quality_rule);
        // "Audio only (MP3)": yt-dlp has no MP3 to offer, so each entry is converted when it
        // completes (P7-7; stored, so it survives a restart).
        let mp3 = {
            let r = req.quality_rule.trim();
            (r.eq_ignore_ascii_case("audio_mp3") || r.eq_ignore_ascii_case("mp3"))
                .then(|| download_core::convert::ConvertTarget::parse("mp3", 0))
                .flatten()
        };
        let batch_id = Uuid::new_v4().to_string();

        let mut job_ids = Vec::with_capacity(req.entries.len());

        for entry in &req.entries {
            let entry_id = Uuid::new_v4().to_string();
            let auth = parse_auth_from_headers_json(&entry.url, headers_json);

            let clean_title = download_files::sanitize_filename(&entry.title);
            let final_name = if req.number_files {
                format!("{:03} - {}", entry.index, clean_title)
            } else if let Some(ref f) = entry.filename {
                download_files::sanitize_filename(f)
            } else {
                clean_title
            };

            let spec = ResolveSpec {
                dir: dest_dir.clone(),
                filename: final_name.clone(),
                connections: 4,
                public_only,
                headers: auth.map(|a| a.custom_headers).unwrap_or_default(),
                format: Some(format_selector.clone()),
            };

            let rec = download_storage::DownloadRecord {
                id: entry_id.clone(),
                kind: download_storage::DownloadKind::Plain,
                parent_id: None,
                url: entry.url.clone(),
                filename: final_name,
                directory: dest_dir.to_string_lossy().to_string(),
                category: if req.quality_rule.to_lowercase().starts_with("audio")
                    || req.quality_rule.to_lowercase().contains("mp3")
                    || req.quality_rule.to_lowercase().contains("m4a")
                {
                    "Audio".to_string()
                } else {
                    "Video".to_string()
                },
                connections: 4,
                total_bytes: None,
                status: "queued".to_string(),
                validator: None,
                ranges: true,
                safe_headers_json: String::new(),
                public_only,
                error_code: None,
                error_message: None,
                final_path: None,
                created_at: iso8601_now(),
                updated_at: iso8601_now(),
                completed_at: None,
                speed_limit: 0,
                file_exists_policy: None,
                queue_name: Some(q_name.clone()),
            };

            if let Ok(storage) = ctx.storage.lock() {
                let _ = storage.upsert_download(&rec);
                let _ = storage.set_resolved_source(&entry_id, &entry.url, Some(&format_selector));
                if let Some(target) = &mp3 {
                    let (f, k) = target.as_setting();
                    let _ = storage.set_conversion(&entry_id, Some((&f, k, Some(&entry.title))));
                }
            }
            if let Some(target) = &mp3 {
                if let Ok(mut m) = ctx.conversions.lock() {
                    m.insert(
                        entry_id.clone(),
                        (target.clone(), Some(entry.title.clone())),
                    );
                }
            }

            register(ctx, &entry_id, JobKind::Resolve(spec), Phase::Ready);
            ctx.scheduler.assign_job(&q_name, &entry_id, false);
            job_ids.push(entry_id);
        }

        persist_queue_items(ctx, &q_name);

        let jobs_to_start = ctx.scheduler.start_queue(&q_name);
        persist_queue_config(ctx, &q_name);
        start_queued(&ctx.shared, ctx.runtime.handle(), &q_name, jobs_to_start);

        write_job_id(&batch_id, out_batch_id, out_batch_id_size);
        DF_OK
    })
}

/// Stores the proxy password in the OS keyring (P7-5); NULL or "" removes it. The proxy is
/// rebuilt at once. Returns DF_ERR_ENGINE when no keyring is available (nothing is written to
/// the database).
///
/// # Safety
/// `handle` must be a live engine handle; `password` NULL or NUL-terminated.
#[no_mangle]
pub unsafe extern "C" fn df_proxy_set_password(
    handle: DfEngineHandle,
    password: *const c_char,
) -> c_int {
    ffi_guard!(DF_ERR_PANIC, {
        if handle.is_null() {
            return DF_ERR_NULL_PTR;
        }
        let pw = match opt_str(password) {
            Ok(p) => p.unwrap_or(""),
            Err(e) => return e,
        };
        let ctx = &*(handle as *const EngineContext);
        let pw_opt = if pw.is_empty() {
            None
        } else {
            Some(pw.to_string())
        };
        *safe_lock(&ctx.cached_proxy_password) = pw_opt.clone();
        ctx.cached_has_proxy_password.store(
            if pw_opt.is_some() { 1 } else { 0 },
            std::sync::atomic::Ordering::SeqCst,
        );

        let settings = ctx
            .storage
            .lock()
            .ok()
            .and_then(|s| s.get_typed_settings().ok());
        if let Some(t) = settings {
            apply_settings(&ctx.engine, &t, pw_opt.as_deref());
        }

        // The keyring write runs off the caller's thread. Writes are numbered and applied under one
        // lock, skipping any that a newer call superseded, so the last password saved is the one
        // kept; a failed write is reported through df_proxy_has_password (Phase 9 review).
        let gen = ctx.proxy_pw_gen.fetch_add(1, Ordering::SeqCst) + 1;
        let shared = Arc::clone(&ctx.shared);
        let pw_str = pw.to_string();
        ctx.runtime.spawn_blocking(move || {
            let _w = shared
                .proxy_pw_write
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if shared.proxy_pw_gen.load(Ordering::SeqCst) != gen {
                return;
            }
            let key = download_storage::secrets::PROXY_KEY;
            let r = if pw_str.is_empty() {
                shared.secrets.delete(key)
            } else {
                shared.secrets.set(key, &pw_str)
            };
            if let Err(e) = r {
                tracing::error!("[DownloadForge FFI] proxy password not saved to the keyring: {e}");
                shared
                    .cached_has_proxy_password
                    .store(DF_ERR_ENGINE, Ordering::SeqCst);
            }
        });
        DF_OK
    })
}

/// 1 when a proxy password is stored, 0 when not, negative on error. The password itself is
/// never handed back to the UI.
///
/// # Safety
/// `handle` must be a live engine handle.
#[no_mangle]
pub unsafe extern "C" fn df_proxy_has_password(handle: DfEngineHandle) -> c_int {
    ffi_guard!(DF_ERR_PANIC, {
        if handle.is_null() {
            return DF_ERR_NULL_PTR;
        }
        let ctx = &*(handle as *const EngineContext);
        ctx.cached_has_proxy_password
            .load(std::sync::atomic::Ordering::SeqCst)
    })
}

/// Expands a wildcard URL template ([001-250], [a-z], step) into a JSON array of URLs (P8-1).
///
/// # Safety
///  must be a valid NUL-terminated string.  must be a non-null pointer to *char.
#[no_mangle]
pub unsafe extern "C" fn df_wildcard_expand(
    pattern: *const c_char,
    out_json: *mut *mut c_char,
) -> c_int {
    ffi_guard!(DF_ERR_PANIC, {
        if pattern.is_null() || out_json.is_null() {
            return DF_ERR_NULL_PTR;
        }
        let pat_str = match CStr::from_ptr(pattern).to_str() {
            Ok(s) => s,
            Err(_) => return DF_ERR_ENGINE,
        };
        match download_core::expand_wildcard(pat_str) {
            Ok(urls) => match serde_json::to_string(&urls) {
                Ok(json) => match CString::new(json) {
                    Ok(c_str) => {
                        *out_json = c_str.into_raw();
                        DF_OK
                    }
                    Err(_) => DF_ERR_ENGINE,
                },
                Err(_) => DF_ERR_ENGINE,
            },
            Err(_) => DF_ERR_ENGINE,
        }
    })
}

/// Imports URLs from text content (.txt, .lst, .csv) into a JSON array of objects (P8-2).
///
/// # Safety
///  must be a valid NUL-terminated string.  must be a non-null pointer to *char.
#[no_mangle]
pub unsafe extern "C" fn df_urllist_import(
    content: *const c_char,
    format_hint: *const c_char,
    out_json: *mut *mut c_char,
) -> c_int {
    ffi_guard!(DF_ERR_PANIC, {
        if content.is_null() || out_json.is_null() {
            return DF_ERR_NULL_PTR;
        }
        let text = match CStr::from_ptr(content).to_str() {
            Ok(s) => s,
            Err(_) => return DF_ERR_ENGINE,
        };
        let hint = if format_hint.is_null() {
            ""
        } else {
            CStr::from_ptr(format_hint).to_str().unwrap_or("")
        };

        // An explicit hint wins; the first line is sniffed only when the caller has none.
        let sniffed_csv = hint.is_empty()
            && text
                .lines()
                .next()
                .is_some_and(|l| l.contains(',') && l.to_ascii_lowercase().contains("url"));
        let items = if hint.eq_ignore_ascii_case("csv") || sniffed_csv {
            download_core::parse_csv(text)
        } else {
            download_core::parse_plain_or_lst(text)
        };

        match serde_json::to_string(&items) {
            Ok(json) => match CString::new(json) {
                Ok(c_str) => {
                    *out_json = c_str.into_raw();
                    DF_OK
                }
                Err(_) => DF_ERR_ENGINE,
            },
            Err(_) => DF_ERR_ENGINE,
        }
    })
}

/// Exports all downloads from storage as a JSON string (P8-2).
///
/// # Safety
/// `handle` must be a valid engine handle. `out_json` must be a non-null pointer to *char.
#[no_mangle]
pub unsafe extern "C" fn df_download_export_all_json(
    handle: DfEngineHandle,
    out_json: *mut *mut c_char,
) -> c_int {
    ffi_guard!(DF_ERR_PANIC, {
        if handle.is_null() || out_json.is_null() {
            return DF_ERR_NULL_PTR;
        }
        let ctx = &*(handle as *const EngineContext);
        let storage = match ctx.storage.lock() {
            Ok(s) => s,
            Err(_) => return DF_ERR_ENGINE,
        };
        match storage.load_all() {
            Ok(items) => {
                let records: Vec<download_storage::DownloadRecord> =
                    items.into_iter().map(|(r, _)| r).collect();
                match serde_json::to_string_pretty(&records) {
                    Ok(json) => match CString::new(json) {
                        Ok(c_str) => {
                            *out_json = c_str.into_raw();
                            DF_OK
                        }
                        Err(_) => DF_ERR_ENGINE,
                    },
                    Err(_) => DF_ERR_ENGINE,
                }
            }
            Err(_) => DF_ERR_ENGINE,
        }
    })
}

/// Called once when a Site Grabber crawl ends. `rc` is `DF_OK` with `json` a JSON array of
/// `DiscoveredFile` objects, or `DF_ERR_ENGINE` with `json` = `{"error_code","message"}`.
/// `json` is valid only during the call, which runs on an engine thread.
pub type DfSpiderCallback =
    unsafe extern "C" fn(user_data: *mut c_void, rc: c_int, json: *const c_char);

/// Starts a Site Grabber crawl on the engine runtime and returns immediately (A5.4, P8-5).
/// `config_json` is a serialized `SpiderConfig`. The callback fires exactly once, unless the
/// engine is destroyed first.
///
/// # Safety
/// `handle` must be a valid engine handle and `config_json` a NUL-terminated string.
/// `user_data` must stay valid until the callback runs.
#[no_mangle]
pub unsafe extern "C" fn df_spider_crawl(
    handle: DfEngineHandle,
    config_json: *const c_char,
    callback: Option<DfSpiderCallback>,
    user_data: *mut c_void,
) -> c_int {
    ffi_guard!(DF_ERR_PANIC, {
        if handle.is_null() || config_json.is_null() {
            return DF_ERR_NULL_PTR;
        }
        let Some(callback) = callback else {
            return DF_ERR_NULL_PTR;
        };
        let ctx = &*(handle as *const EngineContext);
        let raw_cfg = match CStr::from_ptr(config_json).to_str() {
            Ok(s) => s,
            Err(_) => return DF_ERR_INVALID_UTF8,
        };
        let config: download_core::SpiderConfig = match serde_json::from_str(raw_cfg) {
            Ok(cfg) => cfg,
            Err(_) => return DF_ERR_ENGINE,
        };

        // The engine's shared client: the user's proxy applies, and `public_only` is enforced
        // per request, per redirect and at DNS.
        let spider = download_core::Spider::new(config, Arc::new(ctx.http_client.clone()));
        let user = user_data as usize;
        ctx.runtime.spawn(async move {
            let (rc, json) = match spider.crawl().await {
                Ok(files) => (
                    DF_OK,
                    serde_json::to_string(&files).unwrap_or_else(|_| "[]".into()),
                ),
                Err(e) => {
                    let code = match &e {
                        download_core::SpiderError::PolicyBlocked(_) => "POLICY_BLOCKED",
                        download_core::SpiderError::Url(_) => "URL_INVALID",
                        download_core::SpiderError::Http(h) => {
                            if h.code() == "POLICY_BLOCKED" {
                                "POLICY_BLOCKED"
                            } else {
                                "NET_IO"
                            }
                        }
                    };
                    (
                        DF_ERR_ENGINE,
                        serde_json::json!({"error_code": code, "message": e.to_string()})
                            .to_string(),
                    )
                }
            };
            let c = CString::new(json).unwrap_or_default();
            let _ = catch_unwind(|| callback(user as *mut c_void, rc, c.as_ptr()));
        });
        DF_OK
    })
}

/// Frees strings allocated inside a DfSiteCredential.
///
/// # Safety
/// Pointer arguments must be NULL or valid for the call (strings NUL-terminated, output
/// structs writable); `handle`, when taken, must be a live handle from `df_engine_create`.
#[no_mangle]
pub unsafe extern "C" fn df_site_credential_free(cred: *mut DfSiteCredential) {
    ffi_guard!((), {
        if !cred.is_null() {
            if !(*cred).pattern.is_null() {
                let _ = CString::from_raw((*cred).pattern);
                (*cred).pattern = std::ptr::null_mut();
            }
            if !(*cred).username.is_null() {
                let _ = CString::from_raw((*cred).username);
                (*cred).username = std::ptr::null_mut();
            }
            if !(*cred).password.is_null() {
                let _ = CString::from_raw((*cred).password);
                (*cred).password = std::ptr::null_mut();
            }
            if !(*cred).custom_headers_json.is_null() {
                let _ = CString::from_raw((*cred).custom_headers_json);
                (*cred).custom_headers_json = std::ptr::null_mut();
            }
        }
    })
}

/// Internal / test hook verifying that `ffi_guard!` catches panics and returns DF_ERR_PANIC.
///
/// # Safety
/// Always safe to call from C; does not dereference any pointers.
#[no_mangle]
pub unsafe extern "C" fn df_test_panic_hook(should_panic: c_int) -> c_int {
    ffi_guard!(DF_ERR_PANIC, {
        if should_panic != 0 {
            panic!("intentional panic for ffi_guard verification");
        }
        DF_OK
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::CStr;

    /// Phase 7 review: page cookies are not sent to media on another host.
    #[test]
    fn page_cookies_stay_with_the_page_host() {
        let h = HashMap::from([
            ("Cookie".to_string(), "s=SECRET".to_string()),
            ("Referer".to_string(), "https://video.example/".to_string()),
        ]);
        let other = browser_headers_for(&h, Some("video.example"), "https://evil.example/v.mp4");
        assert!(!other.contains_key("Cookie"));
        assert!(other.contains_key("Referer"));
        let same = browser_headers_for(&h, Some("video.example"), "https://VIDEO.example/v.mp4");
        assert_eq!(same.get("Cookie").map(String::as_str), Some("s=SECRET"));
    }

    #[test]
    fn test_version_export() {
        let v_ptr = df_version();
        assert!(!v_ptr.is_null());
        let version_str = unsafe { CStr::from_ptr(v_ptr).to_str().unwrap() };
        assert_eq!(version_str, env!("CARGO_PKG_VERSION"));
    }

    #[test]
    fn test_engine_lifecycle_c_abi() {
        let parts_dir =
            CString::new(std::env::temp_dir().join("df_ffi_test").to_str().unwrap()).unwrap();
        unsafe {
            let handle = df_engine_create(parts_dir.as_ptr());
            assert!(!handle.is_null());

            let mut out_job_id = [0 as c_char; 64];
            let url = CString::new("https://example.com/file.zip").unwrap();
            let dest_dir = CString::new(std::env::temp_dir().to_str().unwrap()).unwrap();

            // Note: probe will fail on mock, but function pointer and parameter passing must succeed
            let rc = df_download_add(
                handle,
                url.as_ptr(),
                std::ptr::null(),
                dest_dir.as_ptr(),
                4,
                out_job_id.as_mut_ptr(),
                64,
            );
            // Even if network probe fails in unit test without network, it handles it safely
            assert!(rc == DF_OK || rc == DF_ERR_ENGINE);

            df_engine_destroy(handle);
        }
    }

    #[test]
    fn test_queue_scheduler_c_abi() {
        let parts_dir =
            CString::new(std::env::temp_dir().join("df_ffi_q_test").to_str().unwrap()).unwrap();
        unsafe {
            let handle = df_engine_create(parts_dir.as_ptr());
            assert!(!handle.is_null());

            let q_name = CString::new("Night Batch").unwrap();
            let job_id = CString::new("job-uuid-1234").unwrap();

            // Create queue
            let rc = df_queue_create(handle, q_name.as_ptr(), 2);
            assert_eq!(rc, DF_OK);

            // An unknown job is refused (it would hold a queue slot forever).
            let rc = df_queue_add_job(handle, q_name.as_ptr(), job_id.as_ptr());
            assert_eq!(rc, DF_ERR_NOT_FOUND);

            // Configure schedule with shutdown
            let rc = df_queue_configure_schedule(
                handle,
                q_name.as_ptr(),
                3600,
                7200,
                1, /* DF_POWER_SHUTDOWN */
            );
            assert_eq!(rc, DF_OK);

            // Stop queue
            let rc = df_queue_stop(handle, q_name.as_ptr());
            assert_eq!(rc, DF_OK);

            df_engine_destroy(handle);
        }
    }

    #[test]
    fn test_site_manager_c_abi() {
        let parts_dir = CString::new(
            std::env::temp_dir()
                .join("df_ffi_site_test")
                .to_str()
                .unwrap(),
        )
        .unwrap();
        unsafe {
            let handle = df_engine_create(parts_dir.as_ptr());
            assert!(!handle.is_null());

            let pattern = CString::new("members.premiumfiles.com").unwrap();
            let username = CString::new("poweruser").unwrap();
            let password = CString::new("hunter2").unwrap();
            let headers = CString::new(r#"{"Cookie":"sess=abc"}"#).unwrap();

            // 1. Save credential
            let rc = df_site_credential_save(
                handle,
                pattern.as_ptr(),
                username.as_ptr(),
                password.as_ptr(),
                headers.as_ptr(),
                1,
            );
            assert_eq!(rc, DF_OK);

            // 2. Get credential
            let host = CString::new("members.premiumfiles.com").unwrap();
            let mut out_cred = DfSiteCredential {
                pattern: std::ptr::null_mut(),
                username: std::ptr::null_mut(),
                password: std::ptr::null_mut(),
                custom_headers_json: std::ptr::null_mut(),
                allow_unencrypted_http: 0,
            };
            let rc_get = df_site_credential_get(handle, host.as_ptr(), &mut out_cred);
            assert_eq!(rc_get, DF_OK);
            assert_eq!(out_cred.allow_unencrypted_http, 1);
            assert!(!out_cred.username.is_null());
            let fetched_user = CStr::from_ptr(out_cred.username).to_str().unwrap();
            assert_eq!(fetched_user, "poweruser");

            df_site_credential_free(&mut out_cred);

            // 3. Delete credential
            let rc_del = df_site_credential_delete(handle, pattern.as_ptr());
            assert_eq!(rc_del, DF_OK);

            // 4. Verify not found
            let rc_not_found = df_site_credential_get(handle, host.as_ptr(), &mut out_cred);
            assert_eq!(rc_not_found, DF_ERR_NOT_FOUND);

            df_engine_destroy(handle);
        }
    }
}
