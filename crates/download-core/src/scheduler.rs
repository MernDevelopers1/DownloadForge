//! DownloadForge Queue Scheduler: Multi-queue automation, concurrency throttle,
//! time-triggered start/stop, and post-download power actions.
//!
//! # MERN Stack Mental Model:
//! - Think of this like a background job processor in Node.js (like `BullMQ`, `Agenda`, or `Celery`).
//! - Each `NamedQueue` is like a job queue that holds items to download.
//! - `max_simultaneous` is like the worker pool concurrency limit (e.g. `concurrency: 2`).
//! - `PowerAction` is like a post-process webhook or system hook when `on("drained")` fires!

use crate::clock::{Clock, SystemClock};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};

/// Power actions that can be triggered when a queue finishes all its downloads.
///
/// In Node.js/MERN terms:
/// This is an enum (like a TypeScript `type PowerAction = "None" | "Shutdown" | "Sleep" | "ExitApp"`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PowerAction {
    None,
    Shutdown,
    Sleep,
    ExitApp,
}

/// Configuration and state for a single download queue.
///
/// In MERN terms:
/// Similar to a MongoDB document representing a Queue:
/// ```js
/// {
///   id: "main",
///   name: "Main download queue",
///   maxSimultaneous: 1,
///   jobIds: ["job-1", "job-2"],
///   activeJobIds: ["job-1"],
///   startAtHour: 2, // 2:00 AM
///   startAtMinute: 0,
///   stopAtHour: 6,
///   stopAtMinute: 0,
///   powerAction: "Shutdown",
///   isRunning: true
/// }
/// ```
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NamedQueue {
    pub name: String,
    pub max_simultaneous: usize,
    pub job_queue: VecDeque<String>,
    pub active_jobs: Vec<String>,
    pub completed_jobs: Vec<String>,
    pub is_running: bool,
    pub start_at_sec: Option<u64>,
    pub stop_at_sec: Option<u64>,
    pub power_action: PowerAction,
}

impl NamedQueue {
    pub fn new(name: impl Into<String>, max_simultaneous: usize) -> Self {
        Self {
            name: name.into(),
            max_simultaneous: max_simultaneous.max(1),
            job_queue: VecDeque::new(),
            active_jobs: Vec::new(),
            completed_jobs: Vec::new(),
            is_running: false,
            start_at_sec: None,
            stop_at_sec: None,
            power_action: PowerAction::None,
        }
    }

    /// Adds a download job ID to this queue.
    /// In MERN terms: like `queue.add({ jobId })` or `array.push(jobId)`.
    pub fn enqueue(&mut self, job_id: impl Into<String>) {
        self.job_queue.push_back(job_id.into());
    }

    /// Starts next available jobs up to `max_simultaneous`.
    /// Returns a list of job IDs that should now begin downloading.
    /// In MERN terms: like a worker pulling tasks while `activeWorkers < maxConcurrency`.
    pub fn pull_next_jobs(&mut self) -> Vec<String> {
        if !self.is_running {
            return Vec::new();
        }

        let mut to_start = Vec::new();
        while self.active_jobs.len() < self.max_simultaneous && !self.job_queue.is_empty() {
            if let Some(job) = self.job_queue.pop_front() {
                self.active_jobs.push(job.clone());
                to_start.push(job);
            }
        }
        to_start
    }

    /// Notifies the queue that a job has finished downloading.
    /// If all queued and active jobs are done, returns the configured `PowerAction`.
    /// In MERN terms: like `queue.on("completed", (job) => { if (queue.isIdle()) triggerAction(); })`.
    pub fn on_job_completed(&mut self, job_id: &str) -> Option<PowerAction> {
        // Remove from active list
        if let Some(pos) = self.active_jobs.iter().position(|j| j == job_id) {
            self.active_jobs.remove(pos);
            self.completed_jobs.push(job_id.to_string());
        }

        // If queue is now completely drained (no active and no remaining jobs)
        if self.is_running && self.active_jobs.is_empty() && self.job_queue.is_empty() {
            self.is_running = false;
            if self.power_action != PowerAction::None {
                return Some(self.power_action);
            }
        }

        None
    }
}

/// Thread-safe Master Queue Scheduler.
///
/// In MERN terms:
/// This is like your central Node.js Queue Manager service (e.g. `SchedulerService.js`)
/// wrapped in an `Arc<Mutex<...>>` (atomic reference counter + mutual exclusion lock)
/// so any thread can read and update queues safely without race conditions!
#[derive(Debug, Clone)]
pub struct QueueScheduler {
    queues: Arc<Mutex<HashMap<String, NamedQueue>>>,
    clock: Arc<dyn Clock>,
}

impl Default for QueueScheduler {
    fn default() -> Self {
        Self::new()
    }
}

impl QueueScheduler {
    /// Creates a new QueueScheduler pre-populated with standard IDM queues:
    /// 1. "Main download queue"
    /// 2. "Synchronization queue"
    ///
    /// Uses SystemClock by default.
    pub fn new() -> Self {
        Self::with_clock(Arc::new(SystemClock))
    }

    /// Creates a new QueueScheduler with an injected Clock (e.g. TestClock for testing).
    pub fn with_clock(clock: Arc<dyn Clock>) -> Self {
        let mut map = HashMap::new();
        map.insert(
            "Main download queue".to_string(),
            NamedQueue::new("Main download queue", 1),
        );
        map.insert(
            "Synchronization queue".to_string(),
            NamedQueue::new("Synchronization queue", 1),
        );

        Self {
            queues: Arc::new(Mutex::new(map)),
            clock,
        }
    }

    pub fn clock(&self) -> &Arc<dyn Clock> {
        &self.clock
    }

    /// Creates or updates a named queue.
    /// In MERN terms: `db.queues.updateOne({ name }, { $set: ... }, { upsert: true })`.
    pub fn create_or_update_queue(&self, name: &str, max_simultaneous: usize) {
        let mut map = self.queues.lock().unwrap();
        map.entry(name.to_string())
            .and_modify(|q| q.max_simultaneous = max_simultaneous.max(1))
            .or_insert_with(|| NamedQueue::new(name, max_simultaneous));
    }

    /// Adds a download job to a specific named queue.
    pub fn add_to_queue(&self, queue_name: &str, job_id: &str) -> bool {
        let mut map = self.queues.lock().unwrap();
        if let Some(q) = map.get_mut(queue_name) {
            q.enqueue(job_id);
            true
        } else {
            false
        }
    }

    /// Configures schedule triggers and post-completion power action for a queue.
    pub fn configure_schedule(
        &self,
        queue_name: &str,
        start_at_sec: Option<u64>,
        stop_at_sec: Option<u64>,
        power_action: PowerAction,
    ) -> bool {
        let mut map = self.queues.lock().unwrap();
        if let Some(q) = map.get_mut(queue_name) {
            q.start_at_sec = start_at_sec;
            q.stop_at_sec = stop_at_sec;
            q.power_action = power_action;
            true
        } else {
            false
        }
    }

    /// Starts processing a queue immediately.
    /// Returns the job IDs that should immediately begin downloading.
    pub fn start_queue(&self, queue_name: &str) -> Vec<String> {
        let mut map = self.queues.lock().unwrap();
        if let Some(q) = map.get_mut(queue_name) {
            q.is_running = true;
            q.pull_next_jobs()
        } else {
            Vec::new()
        }
    }

    /// Pauses a queue from starting any new downloads.
    pub fn stop_queue(&self, queue_name: &str) {
        let mut map = self.queues.lock().unwrap();
        if let Some(q) = map.get_mut(queue_name) {
            q.is_running = false;
        }
    }

    /// Marks a job as completed and pulls the next job in line.
    /// Returns `(next_jobs_to_start, optional_power_action)`.
    pub fn on_job_completed(
        &self,
        queue_name: &str,
        job_id: &str,
    ) -> (Vec<String>, Option<PowerAction>) {
        let mut map = self.queues.lock().unwrap();
        if let Some(q) = map.get_mut(queue_name) {
            let action = q.on_job_completed(job_id);
            let next_jobs = q.pull_next_jobs();
            (next_jobs, action)
        } else {
            (Vec::new(), None)
        }
    }

    /// Executes system power action on Linux / Windows.
    /// In MERN terms: like `child_process.exec("systemctl poweroff")`.
    pub fn execute_power_action(action: PowerAction) -> std::io::Result<()> {
        match action {
            PowerAction::None => Ok(()),
            PowerAction::Shutdown => {
                #[cfg(target_os = "linux")]
                {
                    std::process::Command::new("systemctl")
                        .arg("poweroff")
                        .spawn()?;
                }
                #[cfg(target_os = "windows")]
                {
                    std::process::Command::new("shutdown")
                        .args(["/s", "/t", "30"])
                        .spawn()?;
                }
                Ok(())
            }
            PowerAction::Sleep => {
                #[cfg(target_os = "linux")]
                {
                    std::process::Command::new("systemctl")
                        .arg("suspend")
                        .spawn()?;
                }
                #[cfg(target_os = "windows")]
                {
                    std::process::Command::new("rundll32.exe")
                        .args(["powrprof.dll,SetSuspendState", "0,1,0"])
                        .spawn()?;
                }
                Ok(())
            }
            PowerAction::ExitApp => {
                std::process::exit(0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_queue_concurrency_throttle() {
        let scheduler = QueueScheduler::new();

        // Create a queue with max 2 simultaneous downloads
        scheduler.create_or_update_queue("Night Queue", 2);

        // Add 4 jobs
        scheduler.add_to_queue("Night Queue", "job-1");
        scheduler.add_to_queue("Night Queue", "job-2");
        scheduler.add_to_queue("Night Queue", "job-3");
        scheduler.add_to_queue("Night Queue", "job-4");

        // Start queue: should only start first 2 jobs
        let started = scheduler.start_queue("Night Queue");
        assert_eq!(started, vec!["job-1", "job-2"]);

        // Complete job-1: should now pull job-3
        let (next_jobs, action) = scheduler.on_job_completed("Night Queue", "job-1");
        assert_eq!(next_jobs, vec!["job-3"]);
        assert_eq!(action, None);

        // Complete job-2: should now pull job-4
        let (next_jobs, action) = scheduler.on_job_completed("Night Queue", "job-2");
        assert_eq!(next_jobs, vec!["job-4"]);
        assert_eq!(action, None);

        // Complete job-3: no more jobs in queue, 1 still active (job-4)
        let (next_jobs, action) = scheduler.on_job_completed("Night Queue", "job-3");
        assert!(next_jobs.is_empty());
        assert_eq!(action, None);

        // Configure power action
        scheduler.configure_schedule("Night Queue", None, None, PowerAction::Shutdown);

        // Complete job-4: all jobs finished, queue drained! PowerAction::Shutdown triggers!
        let (next_jobs, action) = scheduler.on_job_completed("Night Queue", "job-4");
        assert!(next_jobs.is_empty());
        assert_eq!(action, Some(PowerAction::Shutdown));
    }
}
