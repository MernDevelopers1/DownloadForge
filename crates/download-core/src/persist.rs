//! Dedicated single-writer persistence coordinator for DownloadForge.
//!
//! Owns the engine's SQLite connection on a dedicated thread and drains queued writes in order,
//! so Tokio workers never block on database I/O (Design Decision D3). Each write commits on its
//! own (`replace_segments` is one transaction); a batch is not a single transaction.

use crate::engine::{DownloadJob, ProgressEvent};
use crate::segment::Segment;
use crate::state::DownloadStatus;
use download_http::RequestAuth;
use download_storage::{
    AttemptRecord, DownloadKind, DownloadRecord, SegmentRecord, Storage, StorageError,
};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::sync::{mpsc, oneshot};

/// Formats UTC timestamp in ISO 8601 (YYYY-MM-DDTHH:MM:SSZ).
pub fn iso8601_now() -> String {
    let now = SystemTime::now();
    let total_secs = now.duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();

    let sec = (total_secs % 60) as u32;
    let total_mins = total_secs / 60;
    let min = (total_mins % 60) as u32;
    let total_hours = total_mins / 60;
    let hour = (total_hours % 24) as u32;
    let total_days = (total_hours / 24) as i64;

    // Gregorian cycle calculations
    let days = total_days + 719_468;
    let era = if days >= 0 { days } else { days - 146096 } / 146097;
    let doe = (days - era * 146097) as u32;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };

    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        y, m, d, hour, min, sec
    )
}

/// Extracts only non-secret headers according to Design Decision D2.
/// Never persists Cookie, Authorization, or Proxy headers.
pub fn extract_safe_headers_and_public_only(auth: Option<&RequestAuth>) -> (String, bool) {
    let Some(auth) = auth else {
        return ("{}".to_string(), false);
    };
    let mut safe = HashMap::new();
    for (k, v) in &auth.custom_headers {
        let k_lower = k.to_ascii_lowercase();
        if matches!(
            k_lower.as_str(),
            "referer" | "user-agent" | "origin" | "accept" | "accept-language" | "accept-encoding"
        ) {
            safe.insert(k.clone(), v.clone());
        }
    }
    let json = serde_json::to_string(&safe).unwrap_or_else(|_| "{}".to_string());
    (json, auth.public_only)
}

/// Snapshot of a download job's current metadata for storage.
#[derive(Debug, Clone)]
pub struct JobSnapshot {
    pub id: String,
    pub kind: DownloadKind,
    pub parent_id: Option<String>,
    pub url: String,
    pub filename: String,
    pub directory: PathBuf,
    pub category: String,
    pub connections: usize,
    pub total_bytes: Option<u64>,
    pub status: DownloadStatus,
    pub validator: Option<String>,
    pub ranges: bool,
    pub safe_headers_json: String,
    pub public_only: bool,
    pub error_code: Option<String>,
    pub error_message: Option<String>,
    pub final_path: Option<PathBuf>,
    pub created_at: String,
    pub updated_at: String,
    pub completed_at: Option<String>,
    pub speed_limit: u64,
    pub file_exists_policy: Option<String>,
    pub queue_name: Option<String>,
}

impl JobSnapshot {
    pub fn from_job(job: &DownloadJob) -> Self {
        let (safe_headers_json, public_only) =
            extract_safe_headers_and_public_only(job.auth.as_ref());
        let now = iso8601_now();
        let file_exists_policy = job.file_exists_policy.map(|p| match p {
            download_files::FileExistsPolicy::Rename => "rename".to_string(),
            download_files::FileExistsPolicy::Overwrite => "overwrite".to_string(),
            download_files::FileExistsPolicy::Ask => "ask".to_string(),
        });
        Self {
            id: job.id.clone(),
            kind: DownloadKind::Plain,
            parent_id: job.parent_id.clone(),
            url: job.url.clone(),
            filename: job.filename.clone(),
            directory: job.directory.clone(),
            category: "General".to_string(),
            connections: job.chunker.segments.len().max(1),
            total_bytes: job.total_bytes,
            status: job.status,
            validator: job.validator.clone(),
            ranges: job.ranges,
            safe_headers_json,
            public_only,
            error_code: None,
            error_message: None,
            final_path: None,
            created_at: now.clone(),
            updated_at: now.clone(),
            completed_at: if job.status == DownloadStatus::Complete {
                Some(now)
            } else {
                None
            },
            speed_limit: job.speed_limit,
            file_exists_policy,
            queue_name: None,
        }
    }

    pub fn to_record(&self) -> DownloadRecord {
        DownloadRecord {
            id: self.id.clone(),
            kind: self.kind,
            parent_id: self.parent_id.clone(),
            url: self.url.clone(),
            filename: self.filename.clone(),
            directory: self.directory.to_string_lossy().to_string(),
            category: self.category.clone(),
            connections: self.connections as u32,
            total_bytes: self.total_bytes,
            status: self.status.as_str().to_string(),
            validator: self.validator.clone(),
            ranges: self.ranges,
            safe_headers_json: self.safe_headers_json.clone(),
            public_only: self.public_only,
            error_code: self.error_code.clone(),
            error_message: self.error_message.clone(),
            final_path: self
                .final_path
                .as_ref()
                .map(|p| p.to_string_lossy().to_string()),
            created_at: self.created_at.clone(),
            updated_at: self.updated_at.clone(),
            completed_at: self.completed_at.clone(),
            speed_limit: self.speed_limit,
            file_exists_policy: self.file_exists_policy.clone(),
            queue_name: self.queue_name.clone(),
        }
    }
}

pub enum Persist {
    Upsert(Box<JobSnapshot>),
    Segments(String, Vec<Segment>),
    Delete(String),
    Attempt {
        download_id: String,
        at: String,
        code: String,
        message: String,
    },
    Flush(oneshot::Sender<()>),
    MakeReadOnlyForTest,
}

#[derive(Clone)]
pub struct JobStoreHandle {
    tx: mpsc::UnboundedSender<Persist>,
    segment_write_counts: Arc<Mutex<HashMap<String, usize>>>,
    job_sinks: Arc<Mutex<HashMap<String, mpsc::Sender<ProgressEvent>>>>,
    job_errors: Arc<Mutex<HashMap<String, String>>>,
    closed: Arc<AtomicBool>,
}

impl JobStoreHandle {
    pub fn upsert(&self, snapshot: JobSnapshot) {
        if !self.closed.load(Ordering::Relaxed) {
            let _ = self.tx.send(Persist::Upsert(Box::new(snapshot)));
        }
    }

    pub fn replace_segments(&self, id: String, segments: Vec<Segment>) {
        if !self.closed.load(Ordering::Relaxed) {
            let _ = self.tx.send(Persist::Segments(id, segments));
        }
    }

    pub fn delete(&self, id: String) {
        if !self.closed.load(Ordering::Relaxed) {
            let _ = self.tx.send(Persist::Delete(id));
        }
    }

    pub fn record_attempt(&self, download_id: String, at: String, code: String, message: String) {
        if !self.closed.load(Ordering::Relaxed) {
            let _ = self.tx.send(Persist::Attempt {
                download_id,
                at,
                code,
                message,
            });
        }
    }

    pub async fn flush(&self) {
        if self.closed.load(Ordering::Relaxed) {
            return;
        }
        let (reply_tx, reply_rx) = oneshot::channel();
        if self.tx.send(Persist::Flush(reply_tx)).is_ok() {
            let _ = reply_rx.await;
        }
    }

    pub fn segment_write_count(&self, id: &str) -> usize {
        let counts = self.segment_write_counts.lock().unwrap();
        counts.get(id).copied().unwrap_or(0)
    }

    pub fn register_sink(&self, id: &str, tx: mpsc::Sender<ProgressEvent>) {
        self.job_sinks.lock().unwrap().insert(id.to_string(), tx);
    }

    pub fn unregister_sink(&self, id: &str) {
        self.job_sinks.lock().unwrap().remove(id);
    }

    pub fn clear_job_error(&self, id: &str) {
        self.job_errors.lock().unwrap().remove(id);
    }

    pub fn get_job_error(&self, id: &str) -> Option<String> {
        self.job_errors.lock().unwrap().get(id).cloned()
    }

    pub fn make_read_only_for_test(&self) {
        if !self.closed.load(Ordering::Relaxed) {
            let _ = self.tx.send(Persist::MakeReadOnlyForTest);
        }
    }
}

pub struct JobStore;

impl JobStore {
    pub fn spawn<P: AsRef<Path>>(db_path: P) -> Result<JobStoreHandle, StorageError> {
        let db_path_buf = db_path.as_ref().to_path_buf();
        // Verify we can open the database before spawning the thread
        let mut storage = Storage::open(&db_path_buf)?;

        let (tx, mut rx) = mpsc::unbounded_channel::<Persist>();
        let segment_write_counts = Arc::new(Mutex::new(HashMap::new()));
        let counts_clone = Arc::clone(&segment_write_counts);
        let job_sinks: Arc<Mutex<HashMap<String, mpsc::Sender<ProgressEvent>>>> =
            Arc::new(Mutex::new(HashMap::new()));
        let sinks_clone = Arc::clone(&job_sinks);
        let job_errors: Arc<Mutex<HashMap<String, String>>> = Arc::new(Mutex::new(HashMap::new()));
        let errors_clone = Arc::clone(&job_errors);
        let closed = Arc::new(AtomicBool::new(false));
        let closed_clone = Arc::clone(&closed);

        std::thread::Builder::new()
            .name("df-store".to_string())
            .spawn(move || {
                let mut flush_responders = Vec::new();

                loop {
                    // Block until at least one message arrives or channel closes
                    let first = match rx.blocking_recv() {
                        Some(msg) => msg,
                        None => break,
                    };

                    let mut batch = vec![first];
                    // Drain any additional queued messages for batching in this tick
                    while let Ok(msg) = rx.try_recv() {
                        batch.push(msg);
                    }

                    // Process batch items using Storage typed APIs
                    for item in batch {
                        match item {
                            Persist::Upsert(snapshot) => {
                                let id = snapshot.id.clone();
                                let total_bytes = snapshot.total_bytes;
                                let record = snapshot.to_record();
                                if let Err(e) = storage.upsert_download(&record) {
                                    let err_msg = e.to_string();
                                    tracing::error!(
                                        "[DownloadForge Storage] ENGINE_DB Upsert error for {}: {}",
                                        id, err_msg
                                    );
                                    errors_clone.lock().unwrap().insert(id.clone(), err_msg.clone());
                                    if let Some(sink) = sinks_clone.lock().unwrap().get(&id) {
                                        let evt = ProgressEvent {
                                            job_id: id,
                                            total_bytes,
                                            downloaded_bytes: 0,
                                            speed_bytes_per_sec: 0,
                                            percent: 0.0,
                                            status: DownloadStatus::Error,
                                            active_connections: 0,
                                            segments: Vec::new(),
                                            error_code: Some("ENGINE_DB".to_string()),
                                            error_message: Some(err_msg),
                                            filename: None,
                                            final_path: None,
                                        };
                                        let _ = sink.try_send(evt);
                                    }
                                }
                            }
                            Persist::Segments(id, segs) => {
                                let seg_records: Vec<SegmentRecord> = segs
                                    .iter()
                                    .map(|s| SegmentRecord {
                                        download_id: id.clone(),
                                        idx: s.index as u32,
                                        start: s.start,
                                        end: s.end,
                                        downloaded: s.downloaded,
                                        done: s.done,
                                    })
                                    .collect();
                                if let Err(e) = storage.replace_segments(&id, &seg_records) {
                                    let err_msg = e.to_string();
                                    tracing::error!(
                                        "[DownloadForge Storage] ENGINE_DB Segments error for {}: {}",
                                        id, err_msg
                                    );
                                    errors_clone.lock().unwrap().insert(id.clone(), err_msg.clone());
                                    if let Some(sink) = sinks_clone.lock().unwrap().get(&id) {
                                        let evt = ProgressEvent {
                                            job_id: id,
                                            total_bytes: None,
                                            downloaded_bytes: segs.iter().map(|s| s.downloaded).sum(),
                                            speed_bytes_per_sec: 0,
                                            percent: 0.0,
                                            status: DownloadStatus::Error,
                                            active_connections: 0,
                                            segments: segs,
                                            error_code: Some("ENGINE_DB".to_string()),
                                            error_message: Some(err_msg),
                                            filename: None,
                                            final_path: None,
                                        };
                                        let _ = sink.try_send(evt);
                                    }
                                } else {
                                    let mut counts = counts_clone.lock().unwrap();
                                    *counts.entry(id).or_insert(0) += 1;
                                }
                            }
                            Persist::Delete(id) => {
                                if let Err(e) = storage.delete_download(&id) {
                                    let err_msg = e.to_string();
                                    tracing::error!(
                                        "[DownloadForge Storage] ENGINE_DB Delete error for {}: {}",
                                        id, err_msg
                                    );
                                    errors_clone.lock().unwrap().insert(id, err_msg);
                                }
                            }
                            Persist::Attempt {
                                download_id,
                                at,
                                code,
                                message,
                            } => {
                                let attempt = AttemptRecord {
                                    download_id: download_id.clone(),
                                    at,
                                    code,
                                    message,
                                };
                                if let Err(e) = storage.record_attempt(&attempt) {
                                    let err_msg = e.to_string();
                                    tracing::error!(
                                        "[DownloadForge Storage] ENGINE_DB Attempt error for {}: {}",
                                        download_id, err_msg
                                    );
                                    errors_clone.lock().unwrap().insert(download_id, err_msg);
                                }
                            }
                            Persist::Flush(responder) => {
                                flush_responders.push(responder);
                            }
                            Persist::MakeReadOnlyForTest => {
                                let _ = storage.make_read_only();
                            }
                        }
                    }

                    // Every write queued before the Flush has now been committed.
                    for resp in flush_responders.drain(..) {
                        let _ = resp.send(());
                    }
                }

                closed_clone.store(true, Ordering::Relaxed);
            })
            .map_err(StorageError::Io)?;

        Ok(JobStoreHandle {
            tx,
            segment_write_counts,
            job_sinks,
            job_errors,
            closed,
        })
    }
}
