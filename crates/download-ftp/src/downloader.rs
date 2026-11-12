//! Segmented, resumable FTP downloads.
//!
//! Layout in the engine's parts directory:
//! - `<job>.ftp.part`: the file being written; every segment writes at its own offset.
//! - `<job>.ftp.json`: size, modification time and per-segment progress. It is written only
//!   after the part file was synced, so it never claims bytes that are not on disk.
//!
//! A resume checks the server's SIZE and MDTM against the saved state; if either changed the
//! download starts again from zero rather than mixing two versions of the file.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use download_core::engine::ProgressEvent;
use download_core::segment::Segment;
use download_core::state::DownloadStatus;
use download_files::{
    resolve_destination_path, sanitize_filename, FileExistsPolicy, PositionalWriter,
};
use serde::{Deserialize, Serialize};
use tokio::io::AsyncReadExt;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use crate::client::{ClientOptions, Session, Target};
use crate::FtpError;

/// Below this size one connection is used.
const MULTI_CONNECTION_MIN: u64 = 1024 * 1024;
const MAX_ATTEMPTS: u32 = 8;
const SAVE_EVERY: Duration = Duration::from_millis(500);

#[derive(Clone, Debug)]
pub struct FtpJob {
    pub url: String,
    pub dest_dir: PathBuf,
    /// Requested file name; empty means "from the URL".
    pub filename: String,
    pub connections: usize,
    /// Site Manager login for this host (URL credentials take precedence).
    pub site_login: Option<(String, String)>,
    pub file_exists: FileExistsPolicy,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
struct SegState {
    start: u64,
    /// Exclusive end; `None` = until EOF (size unknown).
    end: Option<u64>,
    done: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
struct JobState {
    url: String,
    size: Option<u64>,
    mdtm: Option<String>,
    segments: Vec<SegState>,
}

pub struct FtpDownloader {
    job: FtpJob,
    opts: ClientOptions,
    target_concurrency: Arc<std::sync::atomic::AtomicUsize>,
}

struct Shared {
    target: Target,
    opts: ClientOptions,
    writer: PositionalWriter,
    /// Child of the job's token: also cancelled when one segment fails for good, so the others
    /// stop instead of downloading for nothing.
    cancel: CancellationToken,
    /// The server accepts REST; without it a retry starts the range again from zero.
    rest: bool,
    /// Active connection semaphore. Reduced dynamically when server returns 421 Too Many Connections.
    concurrency_limit: Arc<tokio::sync::Semaphore>,
    target_concurrency: Arc<std::sync::atomic::AtomicUsize>,
    active_open_connections: std::sync::atomic::AtomicUsize,
}

impl FtpDownloader {
    pub fn new(job: FtpJob, opts: ClientOptions) -> Self {
        let initial_concurrency = job.connections;
        Self {
            job,
            opts,
            target_concurrency: Arc::new(std::sync::atomic::AtomicUsize::new(initial_concurrency)),
        }
    }

    pub fn target_concurrency(&self) -> usize {
        self.target_concurrency.load(Ordering::SeqCst)
    }

    pub fn job(&self) -> &FtpJob {
        &self.job
    }

    fn part_path(parts_dir: &Path, job_id: &str) -> PathBuf {
        parts_dir.join(format!("{job_id}.ftp.part"))
    }

    fn state_path(parts_dir: &Path, job_id: &str) -> PathBuf {
        parts_dir.join(format!("{job_id}.ftp.json"))
    }

    /// Removes the part and state files (job deleted).
    pub fn discard(parts_dir: &Path, job_id: &str) {
        let _ = std::fs::remove_file(Self::part_path(parts_dir, job_id));
        let _ = std::fs::remove_file(Self::state_path(parts_dir, job_id));
    }

    /// Downloads (or resumes) the file and returns where it was saved.
    pub async fn execute(
        &self,
        job_id: &str,
        parts_dir: &Path,
        cancel: CancellationToken,
        progress: mpsc::Sender<ProgressEvent>,
    ) -> Result<PathBuf, FtpError> {
        let target = Target::parse(&self.job.url, self.job.site_login.clone())?;
        std::fs::create_dir_all(parts_dir)?;

        // Probe: size, modification time and REST support.
        let mut probe = tokio::select! {
            _ = cancel.cancelled() => return Err(FtpError::Cancelled),
            s = Session::open(&target, &self.opts) => s?,
        };
        let size = probe.size(&target.path).await?;
        let mdtm = probe.mdtm(&target.path).await?;
        let rest = probe.supports_rest().await?;
        probe.quit().await;

        let part = Self::part_path(parts_dir, job_id);
        let state_file = Self::state_path(parts_dir, job_id);
        let saved = std::fs::read(&state_file)
            .ok()
            .and_then(|b| serde_json::from_slice::<JobState>(&b).ok());
        let sanitized = target.sanitized_url();
        let mut state = match saved {
            Some(s)
                if rest
                    && (s.url == self.job.url || s.url == sanitized)
                    && s.size == size
                    && s.mdtm == mdtm
                    && part.exists() =>
            {
                s
            }
            _ => {
                // New download, a changed file, or a server that cannot resume.
                let _ = std::fs::remove_file(&part);
                JobState {
                    url: sanitized,
                    size,
                    mdtm: mdtm.clone(),
                    segments: plan(size, rest, self.job.connections),
                }
            }
        };
        let writer = PositionalWriter::open(&part).map_err(to_io)?;
        if let Some(total) = size {
            writer.set_len(total).map_err(to_io)?;
        }
        save_state(&state_file, &state)?;

        let concurrency = state.segments.len().max(1);
        self.target_concurrency.store(concurrency, Ordering::SeqCst);
        let shared = Arc::new(Shared {
            target: target.clone(),
            opts: self.opts.clone(),
            writer,
            cancel: cancel.child_token(),
            rest,
            concurrency_limit: Arc::new(tokio::sync::Semaphore::new(concurrency)),
            target_concurrency: Arc::clone(&self.target_concurrency),
            active_open_connections: std::sync::atomic::AtomicUsize::new(0),
        });
        let counters: Vec<Arc<AtomicU64>> = state
            .segments
            .iter()
            .map(|s| Arc::new(AtomicU64::new(s.done)))
            .collect();

        let mut tasks = Vec::new();
        for (i, seg) in state.segments.iter().enumerate() {
            if seg.end.is_some_and(|e| seg.start + seg.done >= e) {
                continue;
            }
            let (shared, seg, counter) =
                (Arc::clone(&shared), seg.clone(), Arc::clone(&counters[i]));
            tasks.push(tokio::spawn(async move {
                run_segment(&shared, seg, counter).await
            }));
        }

        // Report and save progress until every segment ends.
        let name = self.final_name(&target);
        let started = Instant::now();
        let base: u64 = counters.iter().map(|c| c.load(Ordering::SeqCst)).sum();
        let mut tick = tokio::time::interval(SAVE_EVERY);
        let all = futures_join(tasks);
        tokio::pin!(all);
        let results = loop {
            tokio::select! {
                r = &mut all => break r,
                _ = tick.tick() => {
                    persist(&shared, &state_file, &mut state, &counters)?;
                    let _ = progress.try_send(event(job_id, &state, &counters, &name, base, started, DownloadStatus::Downloading));
                }
            }
        };
        persist(&shared, &state_file, &mut state, &counters)?;

        let mut first_error = None;
        for r in results {
            match r {
                Ok(Ok(())) => {}
                Ok(Err(e)) => {
                    if first_error.is_none() || matches!(first_error, Some(FtpError::Cancelled)) {
                        first_error = Some(e);
                    }
                }
                Err(join) => {
                    first_error = first_error.or(Some(FtpError::Protocol(join.to_string())))
                }
            }
        }
        if cancel.is_cancelled() {
            return Err(FtpError::Cancelled);
        }
        if let Some(e) = first_error {
            return Err(e);
        }

        // Every segment is complete: check the length, then move into place.
        let written: u64 = counters.iter().map(|c| c.load(Ordering::SeqCst)).sum();
        let total = size.unwrap_or(written);
        if written != total {
            return Err(FtpError::Protocol(format!(
                "got {written} of {total} bytes"
            )));
        }
        shared.writer.set_len(total).map_err(to_io)?;
        shared.writer.sync_all().map_err(to_io)?;
        drop(shared);

        std::fs::create_dir_all(&self.job.dest_dir)?;
        let dest = resolve_destination_path(&self.job.dest_dir, &name, self.job.file_exists)
            .await
            .map_err(|e| match e {
                download_files::FileError::AlreadyExists(p) => {
                    FtpError::AlreadyExists(p.display().to_string())
                }
                other => to_io(other),
            })?;
        move_file(&part, &dest)?;
        let _ = std::fs::remove_file(&state_file);

        let mut done = event(
            job_id,
            &state,
            &counters,
            &name,
            base,
            started,
            DownloadStatus::Complete,
        );
        done.percent = 100.0;
        done.total_bytes = Some(total);
        done.downloaded_bytes = total;
        done.filename = dest.file_name().map(|n| n.to_string_lossy().into_owned());
        done.final_path = Some(dest.to_string_lossy().into_owned());
        let _ = progress.send(done).await;
        Ok(dest)
    }

    fn final_name(&self, target: &Target) -> String {
        let requested = self.job.filename.trim();
        let name = if requested.is_empty() {
            target.file_name()
        } else {
            requested.to_string()
        };
        sanitize_filename(&name)
    }
}

/// Splits the file into ranges: several when the size is known, the server resumes and the
/// file is big enough; otherwise one range to EOF.
fn plan(size: Option<u64>, rest: bool, connections: usize) -> Vec<SegState> {
    match size {
        Some(total) if rest && total >= MULTI_CONNECTION_MIN && connections > 1 => {
            let n = (connections.min(16) as u64)
                .min(total / (256 * 1024))
                .max(1);
            let chunk = total / n;
            (0..n)
                .map(|i| SegState {
                    start: i * chunk,
                    end: Some(if i == n - 1 { total } else { (i + 1) * chunk }),
                    done: 0,
                })
                .collect()
        }
        Some(total) => vec![SegState {
            start: 0,
            end: Some(total),
            done: 0,
        }],
        None => vec![SegState {
            start: 0,
            end: None,
            done: 0,
        }],
    }
}

/// Downloads one range, reconnecting on network errors.
async fn run_segment(shared: &Shared, seg: SegState, done: Arc<AtomicU64>) -> Result<(), FtpError> {
    let mut attempt = 0;
    loop {
        match transfer(shared, &seg, &done).await {
            Ok(()) => return Ok(()),
            Err(e)
                if e.is_transient()
                    && attempt + 1 < MAX_ATTEMPTS
                    && !shared.cancel.is_cancelled() =>
            {
                attempt += 1;
                if seg.end.is_none() || !shared.rest {
                    // Without a known size the bytes so far cannot be trusted after a drop.
                    done.store(0, Ordering::SeqCst);
                }
                tokio::select! {
                    _ = shared.cancel.cancelled() => return Err(FtpError::Cancelled),
                    _ = tokio::time::sleep(Duration::from_millis(300 * u64::from(attempt))) => {}
                }
            }
            Err(e) => {
                if !matches!(e, FtpError::Cancelled) {
                    shared.cancel.cancel();
                }
                return Err(e);
            }
        }
    }
}

/// Lowers target concurrency by 1 on a 421 response, but never below active open connections
/// (floor, P10-0 / P11-0). Returns true if concurrency was reduced (and permit should be forgotten).
pub fn adjust_concurrency_on_421(
    target_concurrency: &std::sync::atomic::AtomicUsize,
    active_open_connections: usize,
) -> bool {
    let min_allowed = active_open_connections.max(1);
    target_concurrency
        .try_update(Ordering::SeqCst, Ordering::SeqCst, |c| {
            (c > min_allowed).then(|| c - 1)
        })
        .is_ok()
}

async fn transfer(shared: &Shared, seg: &SegState, done: &AtomicU64) -> Result<(), FtpError> {
    let permit = tokio::select! {
        _ = shared.cancel.cancelled() => return Err(FtpError::Cancelled),
        p = shared.concurrency_limit.acquire() => match p {
            Ok(permit) => permit,
            Err(_) => return Err(FtpError::Cancelled),
        },
    };
    let cancel = &shared.cancel;
    let mut session = match tokio::select! {
        _ = cancel.cancelled() => return Err(FtpError::Cancelled),
        s = Session::open(&shared.target, &shared.opts) => s,
    } {
        Ok(s) => s,
        Err(FtpError::TooManyConnections(msg)) => {
            // Lower target concurrency by forgetting this permit so semaphore capacity permanently shrinks.
            // One atomic step: two tasks hit by 421 at once must not both read 2 and leave 0
            // permits, which would hang every remaining segment (Phase 9 review).
            // Never shrink below the connections this job really has open (Phase 10 review / P10-0).
            let current_open = shared.active_open_connections.load(Ordering::SeqCst);
            if adjust_concurrency_on_421(&shared.target_concurrency, current_open) {
                permit.forget();
            }
            return Err(FtpError::TooManyConnections(msg));
        }
        Err(e) => return Err(e),
    };
    shared
        .active_open_connections
        .fetch_add(1, Ordering::SeqCst);
    struct OpenGuard<'a>(&'a std::sync::atomic::AtomicUsize);
    impl<'a> Drop for OpenGuard<'a> {
        fn drop(&mut self) {
            self.0.fetch_sub(1, Ordering::SeqCst);
        }
    }
    let _open_guard = OpenGuard(&shared.active_open_connections);
    let mut pos = seg.start + done.load(Ordering::SeqCst);
    let mut data = tokio::select! {
        _ = cancel.cancelled() => return Err(FtpError::Cancelled),
        d = session.retr(&shared.target.path, pos) => d?,
    };
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let want = match seg.end {
            Some(end) if pos >= end => {
                // Range complete: abort the rest of the transfer by dropping both connections.
                return Ok(());
            }
            Some(end) => ((end - pos) as usize).min(buf.len()),
            None => buf.len(),
        };
        let n = tokio::select! {
            _ = cancel.cancelled() => return Err(FtpError::Cancelled),
            r = tokio::time::timeout(shared.opts.timeout, data.read(&mut buf[..want])) => r
                .map_err(|_| FtpError::Io(std::io::Error::new(std::io::ErrorKind::TimedOut, "transfer stalled")))??,
        };
        if n == 0 {
            break;
        }
        shared.writer.write_at(pos, &buf[..n]).map_err(to_io)?;
        pos += n as u64;
        done.fetch_add(n as u64, Ordering::SeqCst);
    }
    drop(data);
    if let Some(end) = seg.end {
        if pos < end {
            return Err(FtpError::Io(std::io::ErrorKind::UnexpectedEof.into()));
        }
    }
    session.finish().await?;
    session.quit().await;
    Ok(())
}

/// Syncs the part file, then records what is now durable.
fn persist(
    shared: &Shared,
    path: &Path,
    state: &mut JobState,
    counters: &[Arc<AtomicU64>],
) -> Result<(), FtpError> {
    let snapshot: Vec<u64> = counters.iter().map(|c| c.load(Ordering::SeqCst)).collect();
    shared.writer.sync_all().map_err(to_io)?;
    for (seg, done) in state.segments.iter_mut().zip(snapshot) {
        seg.done = done;
    }
    save_state(path, state)
}

fn save_state(path: &Path, state: &JobState) -> Result<(), FtpError> {
    let tmp = path.with_extension("json.tmp");
    std::fs::write(
        &tmp,
        serde_json::to_vec(state).map_err(|e| FtpError::Protocol(e.to_string()))?,
    )?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

fn event(
    job_id: &str,
    state: &JobState,
    counters: &[Arc<AtomicU64>],
    name: &str,
    base: u64,
    started: Instant,
    status: DownloadStatus,
) -> ProgressEvent {
    let downloaded: u64 = counters.iter().map(|c| c.load(Ordering::SeqCst)).sum();
    let secs = started.elapsed().as_secs_f64().max(0.001);
    let segments = state
        .segments
        .iter()
        .zip(counters)
        .enumerate()
        .map(|(i, (s, c))| {
            let d = c.load(Ordering::SeqCst);
            let end = s.end.unwrap_or(s.start + d);
            Segment {
                index: i,
                start: s.start,
                end: end.saturating_sub(1).max(s.start),
                downloaded: d,
                done: s.end.is_some_and(|e| s.start + d >= e),
            }
        })
        .collect::<Vec<_>>();
    let active = segments.iter().filter(|s| !s.done).count();
    ProgressEvent {
        job_id: job_id.to_string(),
        total_bytes: state.size,
        downloaded_bytes: downloaded,
        speed_bytes_per_sec: (downloaded.saturating_sub(base) as f64 / secs) as u64,
        percent: state
            .size
            .filter(|t| *t > 0)
            .map(|t| (downloaded as f64 * 100.0 / t as f64).min(99.9))
            .unwrap_or(0.0),
        status,
        active_connections: active,
        segments,
        error_code: None,
        error_message: None,
        filename: Some(name.to_string()),
        final_path: None,
    }
}

/// Rename, or copy + remove when the destination is on another file system.
fn move_file(from: &Path, to: &Path) -> Result<(), FtpError> {
    if std::fs::rename(from, to).is_ok() {
        return Ok(());
    }
    std::fs::copy(from, to)?;
    std::fs::remove_file(from)?;
    Ok(())
}

fn to_io(e: download_files::FileError) -> FtpError {
    FtpError::Io(std::io::Error::other(e.to_string()))
}

/// Awaits every task (keeps all results, so a failure does not orphan the others).
async fn futures_join(
    tasks: Vec<tokio::task::JoinHandle<Result<(), FtpError>>>,
) -> Vec<Result<Result<(), FtpError>, tokio::task::JoinError>> {
    let mut out = Vec::with_capacity(tasks.len());
    for t in tasks {
        out.push(t.await);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plans_ranges_that_cover_the_file_exactly() {
        let segs = plan(Some(10 * 1024 * 1024 + 7), true, 4);
        assert_eq!(segs.len(), 4);
        assert_eq!(segs[0].start, 0);
        for w in segs.windows(2) {
            assert_eq!(w[0].end, Some(w[1].start));
        }
        assert_eq!(segs.last().unwrap().end, Some(10 * 1024 * 1024 + 7));
        assert_eq!(plan(Some(100), true, 8).len(), 1);
        assert_eq!(plan(Some(10 * 1024 * 1024), false, 8).len(), 1);
        assert_eq!(
            plan(None, true, 8),
            vec![SegState {
                start: 0,
                end: None,
                done: 0
            }]
        );
    }
}
