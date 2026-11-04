//! DownloadForge Async Engine: Multi-connection worker coordinator and dynamic segmentation runner.

use crate::dynamic_chunker::DynamicChunker;
use crate::segment::Segment;
use crate::state::DownloadStatus;
use download_files::{FileManager, resolve_unique_path, sanitize_filename};
use download_http::{HttpClient, HttpError, RequestAuth};
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;
use thiserror::Error;
use tokio::io::AsyncWriteExt;
use tokio::sync::{mpsc, Mutex, RwLock};
use tokio_util::sync::CancellationToken;

#[derive(Error, Debug)]
pub enum EngineError {
    #[error("HTTP error: {0}")]
    Http(#[from] HttpError),
    #[error("File IO error: {0}")]
    File(#[from] download_files::FileError),
    #[error("Download was cancelled or paused")]
    Cancelled,
    #[error("Download job not found: {0}")]
    NotFound(String),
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
}

#[derive(Debug, Clone)]
pub struct DownloadJob {
    pub id: String,
    pub url: String,
    pub filename: String,
    pub directory: PathBuf,
    pub total_bytes: Option<u64>,
    pub status: DownloadStatus,
    pub validator: Option<String>,
    pub chunker: DynamicChunker,
    pub auth: Option<RequestAuth>,
}

#[derive(Clone)]
pub struct DownloadEngine {
    http_client: HttpClient,
    file_manager: FileManager,
    jobs: Arc<RwLock<Vec<DownloadJob>>>,
}

impl DownloadEngine {
    pub fn new<P: Into<PathBuf>>(parts_dir: P) -> Result<Self, EngineError> {
        let http_client = HttpClient::new()?;
        let file_manager = FileManager::new(parts_dir);
        Ok(Self {
            http_client,
            file_manager,
            jobs: Arc::new(RwLock::new(Vec::new())),
        })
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

    /// Prepares a new download job by probing the URL for Range support and Content-Length.
    pub async fn prepare_job(
        &self,
        id: &str,
        url: &str,
        filename: &str,
        directory: PathBuf,
        connections: usize,
    ) -> Result<DownloadJob, EngineError> {
        self.prepare_job_with_auth(id, url, filename, directory, connections, None).await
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
        let probe = self.http_client.probe_with_auth(url, auth.as_ref()).await?;
        let clean_filename = sanitize_filename(filename);

        let chunker = if probe.ranges && probe.total_bytes.is_some() {
            DynamicChunker::new(probe.total_bytes, connections, 16)
        } else {
            DynamicChunker::new(probe.total_bytes, 1, 1)
        };

        let job = DownloadJob {
            id: id.to_string(),
            url: url.to_string(),
            filename: clean_filename,
            directory,
            total_bytes: probe.total_bytes,
            status: DownloadStatus::Queued,
            validator: probe.validator,
            chunker,
            auth,
        };

        self.jobs.write().await.push(job.clone());
        Ok(job)
    }

    /// Executes the multi-connection download pipeline with real-time dynamic chunk re-splitting.
    pub async fn start_download(
        &self,
        job_id: &str,
        cancel_token: CancellationToken,
        progress_tx: mpsc::Sender<ProgressEvent>,
    ) -> Result<PathBuf, EngineError> {
        let job = {
            let jobs_guard = self.jobs.read().await;
            jobs_guard
                .iter()
                .find(|j| j.id == job_id)
                .cloned()
                .ok_or_else(|| EngineError::NotFound(job_id.to_string()))?
        };

        self.file_manager.ensure_job_dir(&job.id).await?;
        let shared_chunker = Arc::new(Mutex::new(job.chunker.clone()));
        let mut worker_handles = Vec::new();

        let initial_segments: Vec<Segment> = {
            let chunker_guard = shared_chunker.lock().await;
            chunker_guard.segments.clone()
        };

        let active_workers = Arc::new(std::sync::atomic::AtomicUsize::new(0));

        for initial_seg in initial_segments {
            if initial_seg.done || initial_seg.remaining_bytes() == 0 {
                continue;
            }

            let http = self.http_client.clone();
            let fm = self.file_manager.clone();
            let chunker = Arc::clone(&shared_chunker);
            let token = cancel_token.clone();
            let progress_chan = progress_tx.clone();
            let j_id = job.id.clone();
            let j_url = job.url.clone();
            let j_val = job.validator.clone();
            let j_total = job.total_bytes;
            let j_auth = job.auth.clone();
            let workers_counter = Arc::clone(&active_workers);

            let handle = tokio::spawn(async move {
                let mut current_segment = Some(initial_seg);

                while let Some(seg) = current_segment.take() {
                    if token.is_cancelled() {
                        break;
                    }
                    if seg.done || seg.remaining_bytes() == 0 {
                        continue;
                    }

                    workers_counter.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    let seg_idx = seg.index;

                    let part_file_res = fm.open_part_append(&j_id, seg_idx).await;
                    let mut seg_succeeded = false;
                    if let Ok(mut part_file) = part_file_res {
                        let range_res = http
                            .fetch_range_with_auth(
                                &j_url,
                                seg.current_offset(),
                                if seg.end == u64::MAX { None } else { Some(seg.end) },
                                j_val.as_deref(),
                                j_auth.as_ref(),
                            )
                            .await;

                        if let Ok(resp) = range_res {
                            let mut stream = resp.bytes_stream();
                            let start_time = Instant::now();
                            let mut completed_fully = true;

                            let bytes_expected = if seg.end == u64::MAX {
                                u64::MAX
                            } else {
                                seg.remaining_bytes()
                            };
                            let mut seg_bytes_read = 0u64;

                            while let Some(chunk_res) = stream.next().await {
                                if token.is_cancelled() {
                                    completed_fully = false;
                                    break;
                                }

                                if let Ok(chunk) = chunk_res {
                                    let chunk_len = chunk.len() as u64;
                                    let _ = part_file.write_all(&chunk).await;

                                    let mut c = chunker.lock().await;
                                    c.record_progress(seg_idx, chunk_len);
                                    seg_bytes_read += chunk_len;

                                    let total_dl = c.total_downloaded();
                                    let elapsed = start_time.elapsed().as_secs_f64().max(0.001);
                                    let speed = (total_dl as f64 / elapsed) as u64;
                                    let percent = match j_total {
                                        Some(tot) if tot > 0 => (total_dl as f64 / tot as f64) * 100.0,
                                        _ => 0.0,
                                    };

                                    let evt = ProgressEvent {
                                        job_id: j_id.clone(),
                                        total_bytes: j_total,
                                        downloaded_bytes: total_dl,
                                        speed_bytes_per_sec: speed,
                                        percent,
                                        status: DownloadStatus::Downloading,
                                        active_connections: workers_counter.load(std::sync::atomic::Ordering::SeqCst),
                                        segments: c.segments.clone(),
                                    };
                                    let _ = progress_chan.try_send(evt);

                                    // Crucial fix: Once all bytes for this segment are received,
                                    // break immediately so persistent HTTP keep-alive connections don't hang!
                                    if seg_bytes_read >= bytes_expected {
                                        break;
                                    }
                                } else {
                                    completed_fully = false;
                                    break;
                                }
                            }
                            let _ = part_file.flush().await;
                            if completed_fully && !token.is_cancelled() {
                                seg_succeeded = true;
                            }
                        } else if let Err(e) = range_res {
                            eprintln!("[DownloadForge Engine] Range request failed for segment {}: {}", seg_idx, e);
                        }
                    }

                    if seg_succeeded {
                        // Mark this segment done
                        let mut c = chunker.lock().await;
                        c.mark_segment_done(seg_idx);
                        // IDM ACCELERATION MECHANISM:
                        // While other connections are still working, find the largest remaining segment and split it!
                        if !c.is_all_done() {
                            current_segment = c.split_largest_active_segment();
                        }
                    }

                    workers_counter.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
                }
            });

            worker_handles.push(handle);
        }

        // Await all workers
        for handle in worker_handles {
            let _ = handle.await;
        }

        if cancel_token.is_cancelled() {
            let updated_chunker = { shared_chunker.lock().await.clone() };
            let total_dl = updated_chunker.total_downloaded();
            let percent = match job.total_bytes {
                Some(tot) if tot > 0 => (total_dl as f64 / tot as f64) * 100.0,
                _ => 0.0,
            };

            // Save chunker and Paused status back to self.jobs for seamless resumption
            {
                let mut jobs_guard = self.jobs.write().await;
                if let Some(j) = jobs_guard.iter_mut().find(|j| j.id == job_id) {
                    j.chunker = updated_chunker.clone();
                    j.status = DownloadStatus::Paused;
                }
            }

            // Emit explicit Paused progress event with accurate downloaded bytes
            let paused_evt = ProgressEvent {
                job_id: job.id.clone(),
                total_bytes: job.total_bytes,
                downloaded_bytes: total_dl,
                speed_bytes_per_sec: 0,
                percent,
                status: DownloadStatus::Paused,
                active_connections: 0,
                segments: updated_chunker.segments,
            };
            let _ = progress_tx.send(paused_evt).await;

            return Err(EngineError::Cancelled);
        }

        // Assemble all parts into destination file
        let (ordered_indices, is_done, total_dl) = {
            let c = shared_chunker.lock().await;
            (c.ordered_segment_indices(), c.is_all_done(), c.total_downloaded())
        };

        let dest_path = resolve_unique_path(&job.directory, &job.filename).await;

        let should_assemble = is_done || match job.total_bytes {
            Some(tot) if tot > 0 => total_dl >= tot,
            _ => false,
        };

        if should_assemble {
            self.file_manager
                .assemble_parts(&job.id, &ordered_indices, &dest_path)
                .await?;
            self.file_manager.cleanup_job_parts(&job.id).await?;

            {
                let mut jobs_guard = self.jobs.write().await;
                if let Some(j) = jobs_guard.iter_mut().find(|j| j.id == job_id) {
                    j.status = DownloadStatus::Complete;
                }
            }

            let final_bytes = job.total_bytes.unwrap_or(total_dl);
            let final_evt = ProgressEvent {
                job_id: job.id.clone(),
                total_bytes: Some(final_bytes),
                downloaded_bytes: final_bytes,
                speed_bytes_per_sec: 0,
                percent: 100.0,
                status: DownloadStatus::Complete,
                active_connections: 0,
                segments: shared_chunker.lock().await.segments.clone(),
            };
            let _ = progress_tx.send(final_evt).await;
            Ok(dest_path)
        } else {
            let percent = match job.total_bytes {
                Some(tot) if tot > 0 => (total_dl as f64 / tot as f64) * 100.0,
                _ => 0.0,
            };
            let paused_evt = ProgressEvent {
                job_id: job.id.clone(),
                total_bytes: job.total_bytes,
                downloaded_bytes: total_dl,
                speed_bytes_per_sec: 0,
                percent,
                status: DownloadStatus::Paused,
                active_connections: 0,
                segments: shared_chunker.lock().await.segments.clone(),
            };
            let _ = progress_tx.send(paused_evt).await;
            Err(EngineError::Cancelled)
        }
    }
}
