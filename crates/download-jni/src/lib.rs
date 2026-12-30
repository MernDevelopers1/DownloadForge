//! `download-jni`: Mozilla UniFFI Android binding layer for DownloadForge.
//!
//! Provides an idiomatic Kotlin/Java API wrapper around `download-core`, `download-storage`,
//! and `download-api`, adhering strictly to ADR-0005 (platform neutrality, zero Android dependencies
//! inside `download-core` or `download-api`).

uniffi::setup_scaffolding!();

#[cfg(any(target_os = "android", test))]
mod torrent;

use download_api::ErrorCode;
use download_core::engine::{DownloadEngine, ProgressEvent};
use download_core::persist::{iso8601_now, JobStore};
use download_http::{HttpClient, RequestAuth};
use download_storage::{DownloadKind, DownloadRecord, Storage};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, AtomicU64, AtomicU8, Ordering};
use std::sync::{Arc, Mutex, Weak};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use url::Url;
use uuid::Uuid;

#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum DownloadForgeError {
    #[error("Invalid URL: {0}")]
    UrlInvalid(String),
    #[error("Invalid destination path: {0}")]
    PathInvalid(String),
    #[error("Download job not found: {0}")]
    NotFound(String),
    #[error("Download job is already running")]
    AlreadyRunning,
    #[error("Engine error: {0}")]
    Engine(String),
    #[error("Destination URL blocked by safety policy: {0}")]
    PolicyBlocked(String),
    #[error("Invalid state transition")]
    InvalidState,
    #[error("Network error: {0}")]
    Network(String),
    #[error("Storage error: {0}")]
    Storage(String),
}

/// Visualizer segment for multi-connection progress.
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct AndroidSegment {
    pub index: u32,
    pub start: u64,
    pub end: u64,
    pub downloaded: u64,
    pub done: bool,
}

/// Real-time progress update for an active download.
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct AndroidJobProgress {
    pub job_id: String,
    pub status: String,
    pub total_bytes: u64,
    pub downloaded_bytes: u64,
    pub speed_bytes_per_sec: u64,
    pub percent: f64,
    pub filename: String,
    pub final_path: Option<String>,
    pub error_code: Option<String>,
    pub error_message: Option<String>,
    pub segments: Vec<AndroidSegment>,
}

/// Summary of a stored download job.
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct AndroidJobSummary {
    pub id: String,
    pub url: String,
    pub filename: String,
    pub directory: String,
    pub final_path: Option<String>,
    pub total_bytes: u64,
    pub downloaded_bytes: u64,
    pub status: String,
    pub category: String,
    pub error_code: Option<String>,
    pub error_message: Option<String>,
    pub is_public_only: bool,
}

/// Event listener callback implemented by Kotlin in the Android foreground service / ViewModel.
#[uniffi::export(callback_interface)]
pub trait AndroidDownloadListener: Send + Sync {
    fn on_progress(&self, progress: AndroidJobProgress);
    fn on_complete(&self, job_id: String, final_path: String);
    fn on_error(&self, job_id: String, error_code: String, error_message: String);
}

type Listeners = Arc<Mutex<Vec<(u64, Arc<dyn AndroidDownloadListener>)>>>;

/// Calls every registered listener without holding the lock (a listener may add or remove one).
fn emit(listeners: &Listeners, f: impl Fn(&dyn AndroidDownloadListener)) {
    let current: Vec<Arc<dyn AndroidDownloadListener>> = listeners
        .lock()
        .map(|l| l.iter().map(|(_, l)| Arc::clone(l)).collect())
        .unwrap_or_default();
    for l in current {
        f(l.as_ref());
    }
}

/// Bytes on disk for a job the engine knows (the sum of its segments).
async fn downloaded_of(core: &DownloadEngine, id: &str) -> Option<u64> {
    core.get_job(id)
        .await
        .map(|j| j.chunker.segments.iter().map(|s| s.downloaded).sum())
}

struct ActiveJob {
    finished: CancellationToken,
    cancel_token: CancellationToken,
    stop_mode: Arc<AtomicU8>, // 0: None, 1: Pause, 2: Stop
}

/// The parallel-download slots (user request 2026-11-27). Engine jobs hold a slot while they are
/// in `active_jobs`; downloads run outside the engine (yt-dlp) hold one in `external`, with the
/// speed share (KB/s, 0 = none) they were given when they started.
/// Lock order: `active_jobs`, then this.
#[derive(Default)]
struct Slots {
    removing: HashSet<String>,
    /// Jobs asked to start while every slot was taken, in the order they were asked for.
    waiting: VecDeque<String>,
    external: HashMap<String, u64>,
}

/// Primary Android engine entry point.
#[derive(uniffi::Object)]
pub struct AndroidDownloadEngine {
    core: DownloadEngine,
    storage: Arc<Mutex<Storage>>,
    http: Arc<HttpClient>,
    active_jobs: Arc<Mutex<HashMap<String, ActiveJob>>>,
    listeners: Listeners,
    /// Latest downloaded byte count of each running job (the engine's own copy is only
    /// updated when a run ends).
    live_bytes: Arc<Mutex<HashMap<String, u64>>>,
    next_listener: AtomicU64,
    /// Jobs that were running when the process died, handed to the app once (Phase 10 review).
    interrupted: Mutex<Vec<String>>,
    runtime: Mutex<Option<tokio::runtime::Runtime>>,
    handle: tokio::runtime::Handle,
    /// Itself, so a job that ends can start the next waiting one.
    me: Weak<AndroidDownloadEngine>,
    /// Most downloads running at once, engine jobs and external runs together; 0 = no limit.
    max_parallel: AtomicU32,
    slots: Mutex<Slots>,
    /// The user's speed limit for everything together, KB/s (0 = none). Videos get fixed shares
    /// of it; the engine's limiter gets the rest (user decision 2026-11-27: never go over).
    speed_limit: AtomicU64,
}

impl Drop for AndroidDownloadEngine {
    fn drop(&mut self) {
        if let Ok(mut rt_opt) = self.runtime.lock() {
            if let Some(rt) = rt_opt.take() {
                if tokio::runtime::Handle::try_current().is_ok() {
                    let _ = std::thread::spawn(move || drop(rt)).join();
                } else {
                    drop(rt);
                }
            }
        }
    }
}

#[uniffi::export]
impl AndroidDownloadEngine {
    /// Constructs a new DownloadForge engine instance for Android.
    ///
    /// `storage_dir` must be a persistent app-scoped directory (e.g. `context.filesDir.absolutePath`).
    #[uniffi::constructor]
    pub fn new(storage_dir: String) -> Result<Arc<Self>, DownloadForgeError> {
        let base_path = PathBuf::from(&storage_dir);
        let parts_dir = base_path.join("parts");
        std::fs::create_dir_all(&parts_dir).map_err(|e| {
            DownloadForgeError::PathInvalid(format!("Cannot create parts dir: {e}"))
        })?;

        let db_path = base_path.join("downloads.db");
        let storage = Storage::open(&db_path)
            .map_err(|e| DownloadForgeError::Storage(format!("Cannot open database: {e}")))?;
        // Jobs still marked running were cut off by process death; recover() turns them into
        // paused jobs, and the app resumes them (Phase 10 review).
        let interrupted: Vec<String> = storage
            .load_all()
            .map(|rows| {
                rows.into_iter()
                    .filter(|(r, _)| {
                        r.kind == DownloadKind::Plain
                            && matches!(r.status.as_str(), "downloading" | "probing" | "assembling")
                    })
                    .map(|(r, _)| r.id)
                    .collect()
            })
            .unwrap_or_default();
        let storage = Arc::new(Mutex::new(storage));

        let store = JobStore::spawn(&db_path)
            .map_err(|e| DownloadForgeError::Storage(format!("JobStore spawn: {e}")))?;

        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(4)
            .enable_all()
            .thread_name("df-android-worker")
            .build()
            .map_err(|e| DownloadForgeError::Engine(format!("Cannot initialize runtime: {e}")))?;

        let handle = runtime.handle().clone();

        let http = Arc::new(
            HttpClient::new()
                .map_err(|e| DownloadForgeError::Network(format!("HttpClient init: {e}")))?,
        );

        let mut core = DownloadEngine::new(&parts_dir)
            .map_err(|e| DownloadForgeError::Engine(format!("DownloadEngine init: {e}")))?;
        core = core.with_store(store);

        // Recover existing downloads from SQLite (the database, not the parts folder: Phase 10
        // review found every job lost after a restart).
        let core_clone = core.clone();
        let rt_handle = handle.clone();
        let recovered = std::thread::spawn(move || {
            rt_handle.block_on(async move { core_clone.recover(&db_path).await })
        })
        .join()
        .map_err(|_| DownloadForgeError::Engine("recover thread panicked".into()))?;
        recovered.map_err(|e| DownloadForgeError::Storage(format!("Cannot recover jobs: {e}")))?;
        // The engine's store writes in the background; the list must already say "paused".
        if let Ok(st) = storage.lock() {
            for id in &interrupted {
                if let Ok(Some(mut r)) = st.get_download(id) {
                    r.status = "paused".to_string();
                    r.updated_at = iso8601_now();
                    let _ = st.upsert_download(&r);
                }
            }
        }

        Ok(Arc::new_cyclic(|me| Self {
            core,
            storage,
            http,
            active_jobs: Arc::new(Mutex::new(HashMap::new())),
            listeners: Arc::new(Mutex::new(Vec::new())),
            live_bytes: Arc::new(Mutex::new(HashMap::new())),
            next_listener: AtomicU64::new(1),
            interrupted: Mutex::new(interrupted),
            runtime: Mutex::new(Some(runtime)),
            handle,
            me: me.clone(),
            max_parallel: AtomicU32::new(0),
            slots: Mutex::new(Slots::default()),
            speed_limit: AtomicU64::new(0),
        }))
    }
}

impl AndroidDownloadEngine {
    fn slot_free(&self, active: usize, slots: &Slots) -> bool {
        let max = self.max_parallel.load(Ordering::SeqCst) as usize;
        max == 0 || active + slots.external.len() < max
    }

    /// The engine's limiter gets the limit minus the running videos' shares, and at least
    /// 1 KB/s while a limit is on (0 would mean no limit at all).
    fn apply_engine_limit(&self, slots: &Slots) {
        let total = self.speed_limit.load(Ordering::SeqCst);
        let engine = if total == 0 {
            0
        } else {
            total.saturating_sub(slots.external.values().sum()).max(1)
        };
        self.core.set_global_speed_limit(engine);
    }

    /// Starts waiting jobs, oldest first, while slots are free.
    fn start_waiting(&self) {
        loop {
            let next = {
                let active = self.active_jobs.lock().unwrap();
                let slots = self.slots.lock().unwrap();
                if !self.slot_free(active.len(), &slots) {
                    return;
                }
                // Leave the job visible to pause/remove until start_or_wait holds active_jobs.
                match slots.waiting.front().cloned() {
                    Some(id) => id,
                    None => return,
                }
            };
            // A job removed or finished meanwhile is dropped from the line; one that lost its
            // slot to a race goes back to the front and the loop stops.
            let _ = self.start_or_wait(next, true);
        }
    }

    /// Records a job as waiting for a slot and tells the listeners, so the list says "queued".
    fn save_status(&self, rec: &DownloadRecord, status: &str) {
        if let Ok(st) = self.storage.lock() {
            if let Ok(Some(mut r)) = st.get_download(&rec.id) {
                r.status = status.to_string();
                r.updated_at = iso8601_now();
                let _ = st.upsert_download(&r);
            }
        }
    }

    fn notify_status(&self, rec: &DownloadRecord, status: &str) {
        let total = rec.total_bytes.unwrap_or(0);
        let downloaded = self
            .live_bytes
            .lock()
            .unwrap()
            .get(&rec.id)
            .copied()
            .unwrap_or(0);
        let p = AndroidJobProgress {
            job_id: rec.id.clone(),
            status: status.to_string(),
            total_bytes: total,
            downloaded_bytes: downloaded,
            speed_bytes_per_sec: 0,
            percent: if total > 0 {
                downloaded as f64 / total as f64 * 100.0
            } else {
                0.0
            },
            filename: rec.filename.clone(),
            final_path: None,
            error_code: None,
            error_message: None,
            segments: Vec::new(),
        };
        emit(&self.listeners, |l| l.on_progress(p.clone()));
    }

    fn block_on<F>(&self, future: F) -> F::Output
    where
        F: std::future::Future + Send + 'static,
        F::Output: Send + 'static,
    {
        if tokio::runtime::Handle::try_current().is_ok() {
            // Blocking inside a runtime panics: wait on a plain thread instead.
            let handle = self.handle.clone();
            std::thread::spawn(move || handle.block_on(future))
                .join()
                .expect("block_on thread panicked")
        } else {
            self.handle.block_on(future)
        }
    }
}

#[uniffi::export]
impl AndroidDownloadEngine {
    /// Adds a listener for progress, completion and error events; every listener hears every
    /// event (the foreground service and the screen both listen). Returns its id.
    pub fn add_listener(&self, listener: Box<dyn AndroidDownloadListener>) -> u64 {
        let id = self.next_listener.fetch_add(1, Ordering::SeqCst);
        self.listeners
            .lock()
            .unwrap()
            .push((id, Arc::from(listener)));
        id
    }

    /// Removes a listener added with [`Self::add_listener`].
    pub fn remove_listener(&self, id: u64) {
        self.listeners.lock().unwrap().retain(|(l, _)| *l != id);
    }

    /// Jobs that were running when the process last died. Returned once, so the app resumes
    /// each of them a single time.
    pub fn take_interrupted_downloads(&self) -> Vec<String> {
        std::mem::take(&mut *self.interrupted.lock().unwrap())
    }

    /// Adds a new download job.
    ///
    /// When `is_public_only` is true (e.g. from an Android Share Intent, Contract A5.15),
    /// private and loopback destinations are strictly rejected before job creation.
    pub fn add_download(
        &self,
        url: String,
        filename: Option<String>,
        directory: String,
        connections: u32,
        is_public_only: bool,
    ) -> Result<String, DownloadForgeError> {
        self.add_download_with_headers(url, filename, directory, connections, is_public_only, None)
    }

    /// Like `add_download`, plus request headers (JSON object) the origin demands, e.g. the
    /// headers yt-dlp returns for a CDN stream. They are stored so resume sends them again.
    pub fn add_download_with_headers(
        &self,
        url: String,
        filename: Option<String>,
        directory: String,
        connections: u32,
        is_public_only: bool,
        headers_json: Option<String>,
    ) -> Result<String, DownloadForgeError> {
        let custom_headers: std::collections::HashMap<String, String> =
            match headers_json.as_deref().filter(|s| !s.trim().is_empty()) {
                Some(j) => serde_json::from_str(j)
                    .map_err(|e| DownloadForgeError::UrlInvalid(format!("headers: {e}")))?,
                None => Default::default(),
            };
        let parsed_url =
            Url::parse(&url).map_err(|e| DownloadForgeError::UrlInvalid(format!("{url}: {e}")))?;

        if is_public_only {
            let http = Arc::clone(&self.http);
            let u = parsed_url.clone();
            self.block_on(async move { http.check_public(&u).await })
                .map_err(|e| DownloadForgeError::PolicyBlocked(e.to_string()))?;
        }

        // The engine resolves missing names from the final response before the URL.
        let clean_filename = filename.unwrap_or_default();

        let job_id = Uuid::new_v4().to_string();
        let conn = if connections == 0 {
            8
        } else {
            connections as usize
        };
        let dir_path = PathBuf::from(&directory);

        let auth = if is_public_only || !custom_headers.is_empty() {
            Some(RequestAuth {
                public_only: is_public_only,
                custom_headers: custom_headers.clone(),
                ..Default::default()
            })
        } else {
            None
        };

        // Preparation already persists the probed job. Wait for that writer
        // before returning the ID so it cannot overwrite a subsequent pause.
        let core = self.core.clone();
        let id = job_id.clone();
        self.block_on(async move {
            core.prepare_job_with_auth(&id, &url, &clean_filename, dir_path, conn, auth)
                .await
                .map_err(|e| DownloadForgeError::Engine(format!("Engine prepare: {e}")))?;
            let store = core.store().ok_or_else(|| {
                DownloadForgeError::Storage("Missing Android job store".to_string())
            })?;
            store.flush().await;
            if let Some(error) = store.get_job_error(&id) {
                return Err(DownloadForgeError::Storage(error));
            }
            Ok::<(), DownloadForgeError>(())
        })?;

        Ok(job_id)
    }

    /// Record explicit overwrite consent for one queued job only.
    pub fn overwrite_on_completion(&self, job_id: String) -> Result<(), DownloadForgeError> {
        let active = self.active_jobs.lock().unwrap();
        if active.contains_key(&job_id) {
            return Err(DownloadForgeError::AlreadyRunning);
        }
        {
            let storage = self.storage.lock().unwrap();
            let record = storage
                .get_download(&job_id)
                .map_err(|e| DownloadForgeError::Storage(e.to_string()))?
                .ok_or_else(|| DownloadForgeError::NotFound(job_id.clone()))?;
            if record.status != "queued" {
                return Err(DownloadForgeError::InvalidState);
            }
            storage
                .set_job_overrides(&job_id, None, Some("overwrite"), None)
                .map_err(|e| DownloadForgeError::Storage(e.to_string()))?;
        }
        let core = self.core.clone();
        let id = job_id.clone();
        if !self.block_on(async move {
            core.set_job_file_exists_policy(&id, Some(download_files::FileExistsPolicy::Overwrite))
                .await
        }) {
            return Err(DownloadForgeError::NotFound(job_id));
        }
        Ok(())
    }

    /// Starts or resumes a download job. When the parallel-download limit is reached the job
    /// waits as "queued" and starts by itself when a slot frees up.
    pub fn start_download(&self, job_id: String) -> Result<(), DownloadForgeError> {
        self.start_or_wait(job_id, false)
    }

    /// Most downloads running at once (engine jobs and yt-dlp runs together); 0 = no limit.
    /// Running downloads are never stopped by a lower limit; a higher one starts waiting jobs.
    pub fn set_max_parallel_downloads(&self, limit: u32) {
        self.max_parallel.store(limit, Ordering::SeqCst);
        self.start_waiting();
    }

    pub fn max_parallel_downloads(&self) -> u32 {
        self.max_parallel.load(Ordering::SeqCst)
    }

    /// Downloads holding a slot now: running engine jobs plus external runs.
    pub fn running_downloads(&self) -> u32 {
        let active = self.active_jobs.lock().unwrap();
        let slots = self.slots.lock().unwrap();
        (active.len() + slots.external.len()) as u32
    }

    /// A download run outside the engine (yt-dlp) asks for a slot; false means wait and ask
    /// again. Asking again with the same `run_id` while holding a slot keeps it.
    pub fn acquire_external_slot(&self, run_id: String) -> bool {
        let active = self.active_jobs.lock().unwrap();
        let mut slots = self.slots.lock().unwrap();
        if slots.external.contains_key(&run_id) {
            return true;
        }
        // Jobs already waiting go first.
        if !slots.waiting.is_empty() || !self.slot_free(active.len(), &slots) {
            return false;
        }
        // Its fixed share of the speed limit: limit / parallel downloads, so the slots together
        // never go over it (yt-dlp cannot change its rate once it runs).
        let total = self.speed_limit.load(Ordering::SeqCst);
        let max = u64::from(self.max_parallel.load(Ordering::SeqCst));
        let share = if total == 0 {
            0
        } else {
            (total / max.max(1)).max(1)
        };
        slots.external.insert(run_id, share);
        self.apply_engine_limit(&slots);
        true
    }

    /// The speed limit (KB/s) an external run must keep to, given when it took its slot; 0 = none.
    pub fn external_speed_limit(&self, run_id: String) -> u64 {
        self.slots
            .lock()
            .unwrap()
            .external
            .get(&run_id)
            .copied()
            .unwrap_or(0)
    }

    /// The limit the engine's own downloads share now, KB/s (0 = none).
    pub fn engine_speed_limit(&self) -> u64 {
        self.core.global_speed_limit()
    }

    /// The external run ended (finished, failed or stopped): its slot and its speed share go back.
    pub fn release_external_slot(&self, run_id: String) {
        let removed = {
            let mut slots = self.slots.lock().unwrap();
            let removed = slots.external.remove(&run_id).is_some();
            self.apply_engine_limit(&slots);
            removed
        };
        if removed {
            self.start_waiting();
        }
    }
}

impl AndroidDownloadEngine {
    fn finish_removal(
        &self,
        id: &str,
        delete_file: bool,
        finished: Option<CancellationToken>,
    ) -> Result<(), DownloadForgeError> {
        // A cancelled transfer may still enqueue its last checkpoint. Never
        // delete its parts or record until the producer has stopped writing.
        if let Some(done) = finished {
            self.block_on(async move {
                tokio::time::timeout(std::time::Duration::from_secs(30), done.cancelled()).await
            })
            .map_err(|_| DownloadForgeError::Engine("Download is still stopping".into()))?;
        }
        let job_id = id.to_owned();
        let rec = {
            let storage = self.storage.lock().unwrap();
            match storage.get_download(&job_id) {
                Ok(Some(r)) => r,
                Ok(None) => return Err(DownloadForgeError::NotFound(job_id)),
                Err(e) => return Err(DownloadForgeError::Storage(e.to_string())),
            }
        };

        // A planned destination is not an owned file. Only completion records
        // the actual output path (which may have been renamed on collision).
        if delete_file {
            if let Some(path) = rec.final_path.as_deref().filter(|p| !p.is_empty()) {
                if let Err(error) = std::fs::remove_file(Path::new(path)) {
                    if error.kind() != std::io::ErrorKind::NotFound {
                        return Err(DownloadForgeError::Storage(error.to_string()));
                    }
                }
            }
        }

        let core = self.core.clone();
        let jid = job_id.clone();
        self.block_on(async move { core.remove_job(&jid).await })
            .map_err(|e| DownloadForgeError::Storage(e.to_string()))?;

        // Delete from database
        let storage = self.storage.lock().unwrap();
        storage
            .delete_download(&job_id)
            .map_err(|e| DownloadForgeError::Storage(e.to_string()))?;

        Ok(())
    }

    fn start_or_wait(&self, job_id: String, front: bool) -> Result<(), DownloadForgeError> {
        let mut active = self.active_jobs.lock().unwrap();
        if active.contains_key(&job_id) {
            return Err(DownloadForgeError::AlreadyRunning);
        }

        {
            let mut slots = self.slots.lock().unwrap();
            if front {
                if slots.waiting.front() != Some(&job_id) {
                    return Ok(());
                }
                slots.waiting.pop_front();
            }
            if slots.removing.contains(&job_id) {
                return Err(DownloadForgeError::InvalidState);
            }
        }
        // Verify record exists and is not already complete
        let rec = {
            let storage = self.storage.lock().unwrap();
            match storage.get_download(&job_id) {
                Ok(Some(r)) => r,
                Ok(None) => return Err(DownloadForgeError::NotFound(job_id)),
                Err(e) => return Err(DownloadForgeError::Storage(e.to_string())),
            }
        };

        if rec.status == "complete" {
            self.slots.lock().unwrap().waiting.retain(|j| j != &job_id);
            return Err(DownloadForgeError::InvalidState);
        }

        {
            let mut slots = self.slots.lock().unwrap();
            if !self.slot_free(active.len(), &slots) {
                let already = slots.waiting.contains(&job_id);
                if !already {
                    if front {
                        slots.waiting.push_front(job_id.clone());
                    } else {
                        slots.waiting.push_back(job_id.clone());
                    }
                }
                drop(slots);
                if !already {
                    self.save_status(&rec, "queued");
                    drop(active);
                    self.notify_status(&rec, "queued");
                }
                return Ok(());
            }
            slots.waiting.retain(|j| j != &job_id);
        }

        let cancel_token = CancellationToken::new();
        let stop_mode = Arc::new(AtomicU8::new(0));

        let finished = CancellationToken::new();
        active.insert(
            job_id.clone(),
            ActiveJob {
                finished: finished.clone(),
                cancel_token: cancel_token.clone(),
                stop_mode: Arc::clone(&stop_mode),
            },
        );
        drop(active);

        let core = self.core.clone();
        let storage = Arc::clone(&self.storage);
        let listeners = Arc::clone(&self.listeners);
        let live_bytes = Arc::clone(&self.live_bytes);
        let active_jobs = Arc::clone(&self.active_jobs);
        let me = self.me.clone();
        let jid = job_id.clone();
        let fname = rec.filename.clone();

        self.handle.spawn(async move {
            let (progress_tx, mut progress_rx) = mpsc::channel::<ProgressEvent>(128);

            // Background task to pump progress events to the listener
            let listener_pump = Arc::clone(&listeners);
            let live_pump = Arc::clone(&live_bytes);
            let jid_pump = jid.clone();
            let fname_pump = fname.clone();
            let pump_handle = tokio::spawn(async move {
                while let Some(evt) = progress_rx.recv().await {
                    let segments = evt
                        .segments
                        .into_iter()
                        .map(|s| AndroidSegment {
                            index: s.index as u32,
                            start: s.start,
                            end: s.end,
                            downloaded: s.downloaded,
                            done: s.done,
                        })
                        .collect();

                    live_pump
                        .lock()
                        .unwrap()
                        .insert(jid_pump.clone(), evt.downloaded_bytes);
                    let total = evt.total_bytes.unwrap_or(0);
                    let percent = if total > 0 {
                        (evt.downloaded_bytes as f64 / total as f64) * 100.0
                    } else {
                        0.0
                    };

                    let p = AndroidJobProgress {
                        job_id: jid_pump.clone(),
                        status: evt.status.as_str().to_string(),
                        total_bytes: total,
                        downloaded_bytes: evt.downloaded_bytes,
                        speed_bytes_per_sec: evt.speed_bytes_per_sec,
                        percent,
                        filename: fname_pump.clone(),
                        final_path: None,
                        error_code: None,
                        error_message: None,
                        segments,
                    };

                    emit(&listener_pump, |l| l.on_progress(p.clone()));
                }
            });

            // Execute core download
            // Signal before waiting for callbacks, which may call remove_download.
            let finished = finished.drop_guard();
            let result = core.start_download(&jid, cancel_token, progress_tx).await;
            drop(finished);
            let _ = pump_handle.await;

            // Remove from active map
            active_jobs.lock().unwrap().remove(&jid);
            live_bytes.lock().unwrap().remove(&jid);

            match result {
                Ok(final_path) => {
                    let path_str = final_path.to_string_lossy().to_string();
                    if let Ok(st) = storage.lock() {
                        if let Ok(Some(mut r)) = st.get_download(&jid) {
                            r.status = "complete".to_string();
                            r.final_path = Some(path_str.clone());
                            r.completed_at = Some(iso8601_now());
                            r.updated_at = iso8601_now();
                            let _ = st.upsert_download(&r);
                        }
                    }
                    emit(&listeners, |l| l.on_complete(jid.clone(), path_str.clone()));
                }
                Err(e) => {
                    let mode = stop_mode.load(Ordering::SeqCst);
                    let (status_str, err_code, err_msg) = if mode == 1 {
                        ("paused".to_string(), None, None)
                    } else if mode == 2 {
                        ("stopped".to_string(), None, None)
                    } else {
                        let code_str = e.code();
                        let user_facing = ErrorCode::from_code_str(&code_str)
                            .map(|c| c.user_facing_message().to_string())
                            .unwrap_or_else(|| e.to_string());
                        ("error".to_string(), Some(code_str), Some(user_facing))
                    };

                    if let Ok(st) = storage.lock() {
                        if let Ok(Some(mut r)) = st.get_download(&jid) {
                            r.status = status_str;
                            r.error_code = err_code.clone();
                            r.error_message = err_msg.clone();
                            r.updated_at = iso8601_now();
                            let _ = st.upsert_download(&r);
                        }
                    }

                    if let (Some(code), Some(msg)) = (err_code, err_msg) {
                        emit(&listeners, |l| {
                            l.on_error(jid.clone(), code.clone(), msg.clone())
                        });
                    }
                }
            }

            // Its slot is free: the next waiting job starts.
            if let Some(engine) = me.upgrade() {
                engine.start_waiting();
            }
        });

        Ok(())
    }
}

#[uniffi::export]
impl AndroidDownloadEngine {
    /// Drain pending starts before cancelling writers so released slots cannot restart the queue.
    /// External WorkManager jobs have stop semantics and are intentionally separate.
    pub fn pause_all_downloads(&self) -> u32 {
        let active = self.active_jobs.lock().unwrap();
        let waiting = std::mem::take(&mut self.slots.lock().unwrap().waiting);
        let mut paused = Vec::new();
        for id in waiting {
            let rec = self
                .storage
                .lock()
                .unwrap()
                .get_download(&id)
                .ok()
                .flatten();
            if let Some(rec) = rec {
                self.save_status(&rec, "paused");
                paused.push(rec);
            }
        }
        let mut count = paused.len() as u32;
        for job in active.values() {
            if job
                .stop_mode
                .compare_exchange(0, 1, Ordering::SeqCst, Ordering::SeqCst)
                .is_ok()
            {
                job.cancel_token.cancel();
                count += 1;
            }
        }
        drop(active);
        for rec in paused {
            self.notify_status(&rec, "paused");
        }
        count
    }

    /// Pauses an active download.
    pub fn pause_download(&self, job_id: String) -> Result<(), DownloadForgeError> {
        let active = self.active_jobs.lock().unwrap();
        if let Some(job) = active.get(&job_id) {
            job.stop_mode.store(1, Ordering::SeqCst); // 1 = pause
            job.cancel_token.cancel();
            return Ok(());
        }

        // A job waiting for a slot leaves the line and says so.
        let was_waiting = {
            let mut slots = self.slots.lock().unwrap();
            let before = slots.waiting.len();
            slots.waiting.retain(|j| j != &job_id);
            slots.waiting.len() != before
        };
        if was_waiting {
            let rec = self
                .storage
                .lock()
                .unwrap()
                .get_download(&job_id)
                .ok()
                .flatten();
            if let Some(rec) = rec {
                self.save_status(&rec, "paused");
                drop(active);
                self.notify_status(&rec, "paused");
                return Ok(());
            }
        }

        // If not running, mark paused in database directly
        let storage = self.storage.lock().unwrap();
        if let Ok(Some(mut r)) = storage.get_download(&job_id) {
            if r.status != "complete" {
                r.status = "paused".to_string();
                r.updated_at = iso8601_now();
                let _ = storage.upsert_download(&r);
                return Ok(());
            }
        }
        Err(DownloadForgeError::NotFound(job_id))
    }

    /// Resumes a paused or stopped download.
    pub fn resume_download(&self, job_id: String) -> Result<(), DownloadForgeError> {
        self.start_download(job_id)
    }

    /// Removes a download job and optionally deletes downloaded / partial files.
    pub fn remove_download(
        &self,
        job_id: String,
        delete_file: bool,
    ) -> Result<(), DownloadForgeError> {
        let finished = {
            let active = self.active_jobs.lock().unwrap();
            let mut slots = self.slots.lock().unwrap();
            if !slots.removing.insert(job_id.clone()) {
                return Err(DownloadForgeError::InvalidState);
            }
            slots.waiting.retain(|j| j != &job_id);
            active.get(&job_id).map(|job| {
                job.stop_mode.store(2, Ordering::SeqCst);
                job.cancel_token.cancel();
                job.finished.clone()
            })
        };
        let result = self.finish_removal(&job_id, delete_file, finished);
        self.slots.lock().unwrap().removing.remove(&job_id);
        result
    }

    /// Lists all download jobs stored in the SQLite database.
    pub fn list_downloads(&self) -> Result<Vec<AndroidJobSummary>, DownloadForgeError> {
        let records = self
            .storage
            .lock()
            .unwrap()
            .load_all()
            .map_err(|e| DownloadForgeError::Storage(e.to_string()))?;
        let ids: Vec<String> = records.iter().map(|(r, _)| r.id.clone()).collect();
        let core = self.core.clone();
        let live = self.live_bytes.lock().unwrap().clone();
        let done: HashMap<String, u64> = self.block_on(async move {
            let mut m = live;
            for id in ids {
                if m.contains_key(&id) {
                    continue;
                }
                if let Some(d) = downloaded_of(&core, &id).await {
                    m.insert(id, d);
                }
            }
            m
        });

        Ok(records
            .into_iter()
            .map(|(r, segs)| AndroidJobSummary {
                downloaded_bytes: if r.status == "complete" {
                    r.total_bytes.unwrap_or(0)
                } else {
                    done.get(&r.id)
                        .copied()
                        .unwrap_or_else(|| segs.iter().map(|s| s.downloaded).sum())
                },
                id: r.id,
                url: r.url,
                filename: r.filename,
                directory: r.directory,
                final_path: r.final_path,
                total_bytes: r.total_bytes.unwrap_or(0),
                status: r.status,
                category: r.category,
                error_code: r.error_code,
                error_message: r.error_message,
                is_public_only: r.public_only,
            })
            .collect())
    }

    /// Gets current progress snapshot for a specific job.
    pub fn get_job_progress(&self, job_id: String) -> Option<AndroidJobProgress> {
        let rec = self.storage.lock().unwrap().get_download(&job_id).ok()??;
        let total = rec.total_bytes.unwrap_or(0);
        let complete = rec.status == "complete";
        let downloaded = if complete {
            total
        } else {
            let live = self.live_bytes.lock().unwrap().get(&job_id).copied();
            live.unwrap_or_else(|| {
                let core = self.core.clone();
                self.block_on(async move { downloaded_of(&core, &job_id).await })
                    .unwrap_or(0)
            })
        };

        Some(AndroidJobProgress {
            job_id: rec.id,
            status: rec.status,
            total_bytes: total,
            downloaded_bytes: downloaded,
            speed_bytes_per_sec: 0,
            percent: if complete {
                100.0
            } else if total > 0 {
                (downloaded as f64 / total as f64 * 100.0).min(100.0)
            } else {
                0.0
            },
            filename: rec.filename,
            final_path: rec.final_path,
            error_code: rec.error_code,
            error_message: rec.error_message,
            segments: Vec::new(),
        })
    }

    /// Sets the speed limit for all downloads together in KB/s (0 = unlimited). Videos already
    /// running keep their share; the engine's downloads get the rest at once.
    pub fn set_global_speed_limit(&self, kbps: u64) {
        self.speed_limit.store(kbps, Ordering::SeqCst);
        let slots = self.slots.lock().unwrap();
        self.apply_engine_limit(&slots);
    }

    /// Sets per-job bandwidth throttle limit in KB/s (0 = unlimited).
    pub fn set_job_speed_limit(&self, job_id: String, kbps: u64) {
        let core = self.core.clone();
        self.block_on(async move { core.set_job_speed_limit(&job_id, kbps).await });
    }
}
