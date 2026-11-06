//! DownloadForge Queue Scheduler: Multi-queue automation, concurrency throttle,
//! time-triggered start/stop, and post-download power actions.
//!
//! # MERN Stack Mental Model:
//! - Think of this like a background job processor in Node.js (like `BullMQ`, `Agenda`, or `Celery`).
//! - Each `NamedQueue` is like a job queue that holds items to download.
//! - `max_simultaneous` is like the worker pool concurrency limit (e.g. `concurrency: 2`).
//! - `PowerAction` is like a post-process webhook or system hook when `on("drained")` fires!

use crate::clock::{Clock, SystemClock};
pub use crate::power::PowerAction;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::{Arc, Mutex};

/// The mode / cadence of queue scheduling.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ScheduleType {
    #[default]
    Manual,
    Once,
    Daily,
    Weekly,
}

/// Configuration settings for queue execution cadence and post-completion actions.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QueueScheduleConfig {
    pub schedule_type: ScheduleType,
    /// Seconds from midnight (0 .. 86399) or unix epoch timestamp for `Once`
    pub start_time_secs: Option<u64>,
    /// Optional stop time in seconds from midnight (0 .. 86399)
    pub stop_time_secs: Option<u32>,
    /// Bitmask of active days (bit 0 = Sun, 1 = Mon, ..., 6 = Sat; 127 = all days)
    pub days_mask: u8,
    /// Maximum concurrent downloads running for this queue
    pub max_simultaneous: usize,
    /// Maximum retries for failed downloads before moving to next item
    pub retry_count_on_failure: u32,
    /// Power action when all downloads finish
    pub power_action: PowerAction,
    /// Whether this queue acts as a synchronization queue (periodic remote checks)
    pub is_sync: bool,
    /// Interval in seconds for periodic synchronization checks
    pub sync_interval_secs: u32,
}

impl Default for QueueScheduleConfig {
    fn default() -> Self {
        Self {
            schedule_type: ScheduleType::Manual,
            start_time_secs: None,
            stop_time_secs: None,
            days_mask: 127,
            max_simultaneous: 1,
            retry_count_on_failure: 0,
            power_action: PowerAction::None,
            is_sync: false,
            sync_interval_secs: 300,
        }
    }
}

/// Event returned by `QueueScheduler::tick()`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchedulerTickEvent {
    pub queue_name: String,
    pub started_jobs: Vec<String>,
    pub stopped: bool,
    /// Jobs that were running when the stop time was reached. They are back at the front of the
    /// queue; the caller must pause them.
    pub stopped_jobs: Vec<String>,
    pub power_action: Option<PowerAction>,
}

/// Configuration and state for a single download queue.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NamedQueue {
    pub name: String,
    pub config: QueueScheduleConfig,
    pub job_queue: VecDeque<String>,
    pub active_jobs: Vec<String>,
    pub completed_jobs: Vec<String>,
    pub failed_jobs: Vec<String>,
    pub retry_attempts: HashMap<String, u32>,
    pub is_running: bool,
    pub executed_once: bool,
    pub last_start_day: Option<u64>,
    /// Started by hand ("Start now"): the time window does not stop it until it drains.
    #[serde(default)]
    pub manual_run: bool,
    /// Stopped by hand inside its time window: the window does not restart it until the window
    /// has ended.
    #[serde(default)]
    pub hold_until_window_end: bool,
    /// Local epoch second of the last synchronization check (sync queues only).
    #[serde(default)]
    pub last_sync_check: Option<u64>,
}

impl NamedQueue {
    pub fn new(name: impl Into<String>, max_simultaneous: usize) -> Self {
        let name_str = name.into();
        let is_sync = name_str == "Synchronization queue";
        let config = QueueScheduleConfig {
            max_simultaneous: max_simultaneous.max(1),
            is_sync,
            ..Default::default()
        };
        Self {
            name: name_str,
            config,
            job_queue: VecDeque::new(),
            active_jobs: Vec::new(),
            completed_jobs: Vec::new(),
            failed_jobs: Vec::new(),
            retry_attempts: HashMap::new(),
            is_running: false,
            executed_once: false,
            last_start_day: None,
            manual_run: false,
            hold_until_window_end: false,
            last_sync_check: None,
        }
    }

    fn contains(&self, job_id: &str) -> bool {
        self.active_jobs.iter().any(|j| j == job_id)
            || self.job_queue.iter().any(|j| j == job_id)
            || self.completed_jobs.iter().any(|j| j == job_id)
            || self.failed_jobs.iter().any(|j| j == job_id)
    }

    /// Removes the job from every list. Returns true when it was active.
    fn forget(&mut self, job_id: &str) -> bool {
        let was_active = self.active_jobs.iter().any(|j| j == job_id);
        self.active_jobs.retain(|j| j != job_id);
        self.job_queue.retain(|j| j != job_id);
        self.completed_jobs.retain(|j| j != job_id);
        self.failed_jobs.retain(|j| j != job_id);
        self.retry_attempts.remove(job_id);
        was_active
    }

    /// Queue drained while running: stop, and report it (`Some`, with the configured action,
    /// possibly `PowerAction::None`). Fires once per run because `is_running` is cleared.
    fn finish_if_drained(&mut self) -> Option<PowerAction> {
        if self.is_running && self.active_jobs.is_empty() && self.job_queue.is_empty() {
            self.is_running = false;
            self.manual_run = false;
            return Some(self.config.power_action);
        }
        None
    }

    /// Stops the queue and puts its running jobs back at the front, in order. Returns them so the
    /// caller can pause them.
    fn halt(&mut self) -> Vec<String> {
        self.is_running = false;
        self.manual_run = false;
        let running = std::mem::take(&mut self.active_jobs);
        for id in running.iter().rev() {
            self.job_queue.push_front(id.clone());
        }
        running
    }

    pub fn is_sync_queue(&self) -> bool {
        self.name == "Synchronization queue" || self.config.is_sync
    }

    /// Re-enqueues a completed job for redownload because its remote content/validator changed.
    pub fn reenqueue_changed_job(&mut self, job_id: &str) -> bool {
        if let Some(pos) = self.completed_jobs.iter().position(|id| id == job_id) {
            self.completed_jobs.remove(pos);
            self.job_queue.push_back(job_id.to_string());
            true
        } else {
            false
        }
    }

    pub fn max_simultaneous(&self) -> usize {
        self.config.max_simultaneous
    }

    pub fn set_max_simultaneous(&mut self, limit: usize) {
        self.config.max_simultaneous = limit.max(1);
    }

    pub fn power_action(&self) -> PowerAction {
        self.config.power_action
    }

    pub fn set_power_action(&mut self, action: PowerAction) {
        self.config.power_action = action;
    }

    pub fn start_at_sec(&self) -> Option<u64> {
        self.config.start_time_secs
    }

    pub fn stop_at_sec(&self) -> Option<u64> {
        self.config.stop_time_secs.map(|s| s as u64)
    }

    /// Adds a download job ID to this queue.
    pub fn enqueue(&mut self, job_id: impl Into<String>) {
        self.job_queue.push_back(job_id.into());
    }

    /// Moves a queued job forward or backward in line.
    pub fn reorder(&mut self, job_id: &str, new_position: usize) -> bool {
        if let Some(idx) = self.job_queue.iter().position(|j| j == job_id) {
            let item = self.job_queue.remove(idx).unwrap();
            let target = new_position.min(self.job_queue.len());
            self.job_queue.insert(target, item);
            true
        } else {
            false
        }
    }

    /// Starts next available jobs up to `max_simultaneous`.
    pub fn pull_next_jobs(&mut self) -> Vec<String> {
        if !self.is_running {
            return Vec::new();
        }

        let mut to_start = Vec::new();
        while self.active_jobs.len() < self.config.max_simultaneous && !self.job_queue.is_empty() {
            if let Some(job) = self.job_queue.pop_front() {
                self.active_jobs.push(job.clone());
                to_start.push(job);
            }
        }
        to_start
    }

    /// Notifies the queue that a job has finished downloading (also when it ran outside the
    /// queue, e.g. started by hand while waiting). Returns `Some(action)` when the queue drained;
    /// the action may be `PowerAction::None`.
    pub fn on_job_completed(&mut self, job_id: &str) -> Option<PowerAction> {
        let was_listed = self.forget(job_id);
        let _ = was_listed;
        self.completed_jobs.push(job_id.to_string());
        self.finish_if_drained()
    }

    /// Notifies the queue that a job failed.
    /// Returns `(next_jobs_to_start, will_retry_this_job, optional_power_action)`.
    pub fn on_job_failed(&mut self, job_id: &str) -> (Vec<String>, bool, Option<PowerAction>) {
        let attempts_so_far = self.retry_attempts.get(job_id).copied().unwrap_or(0);
        self.forget(job_id);
        self.retry_attempts
            .insert(job_id.to_string(), attempts_so_far);
        let attempts = self.retry_attempts.entry(job_id.to_string()).or_insert(0);
        *attempts += 1;

        if *attempts <= self.config.retry_count_on_failure {
            // Re-enqueue at front to retry immediately
            self.job_queue.push_front(job_id.to_string());
            let next = self.pull_next_jobs();
            (next, true, None)
        } else {
            self.retry_attempts.remove(job_id);
            self.failed_jobs.push(job_id.to_string());
            let next = self.pull_next_jobs();
            let action = self.finish_if_drained();
            (next, false, action)
        }
    }
}

/// Thread-safe Master Queue Scheduler.
#[derive(Debug, Clone)]
pub struct QueueScheduler {
    queues: Arc<Mutex<HashMap<String, NamedQueue>>>,
    clock: Arc<dyn Clock>,
    /// Offset of the user's local time from UTC in seconds (DST included). Schedule times are
    /// local wall-clock times; the desktop keeps this current.
    utc_offset_secs: Arc<AtomicI32>,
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
            utc_offset_secs: Arc::new(AtomicI32::new(0)),
        }
    }

    /// Sets the local time zone offset from UTC in seconds (e.g. +18000 for UTC+5).
    pub fn set_utc_offset_secs(&self, offset: i32) {
        self.utc_offset_secs.store(offset, Ordering::SeqCst);
    }

    pub fn utc_offset_secs(&self) -> i32 {
        self.utc_offset_secs.load(Ordering::SeqCst)
    }

    /// Current local time as seconds since the Unix epoch.
    fn local_now_secs(&self) -> u64 {
        let utc = self.clock.now_secs() as i64;
        (utc + self.utc_offset_secs() as i64).max(0) as u64
    }

    /// Puts a job into `queue_name`, removing it from every other queue first ("Move to queue").
    /// A finished job is listed as completed (what a synchronization queue checks); any other job
    /// waits in line. A job that is running stays running and now counts against the new queue.
    /// Returns the names of the queues it was removed from, or `None` for an unknown queue.
    pub fn assign_job(
        &self,
        queue_name: &str,
        job_id: &str,
        complete: bool,
    ) -> Option<(Vec<String>, Vec<String>)> {
        let mut map = self.queues.lock().unwrap();
        if !map.contains_key(queue_name) {
            return None;
        }
        let mut left = Vec::new();
        let mut was_active = false;
        for (name, q) in map.iter_mut() {
            if q.contains(job_id) {
                was_active |= q.forget(job_id);
                if name != queue_name {
                    left.push(name.clone());
                }
            }
        }
        let q = map.get_mut(queue_name).expect("checked above");
        if was_active {
            q.active_jobs.push(job_id.to_string());
        } else if complete {
            q.completed_jobs.push(job_id.to_string());
        } else {
            q.enqueue(job_id);
        }
        let next = q.pull_next_jobs();
        Some((left, next))
    }

    /// Records a finished job that was listed as completed when the queues were restored.
    pub fn add_completed(&self, queue_name: &str, job_id: &str) -> bool {
        let mut map = self.queues.lock().unwrap();
        match map.get_mut(queue_name) {
            Some(q) if !q.contains(job_id) => {
                q.completed_jobs.push(job_id.to_string());
                true
            }
            _ => false,
        }
    }

    /// Removes a job from every queue (the download was deleted). Returns
    /// `(queue_name, next_jobs_to_start, drained_action)` for the queue that held it.
    pub fn forget_job(&self, job_id: &str) -> Option<(String, Vec<String>, Option<PowerAction>)> {
        let mut map = self.queues.lock().unwrap();
        for (name, q) in map.iter_mut() {
            if q.contains(job_id) {
                q.forget(job_id);
                let next = q.pull_next_jobs();
                let action = q.finish_if_drained();
                return Some((name.clone(), next, action));
            }
        }
        None
    }

    /// Sync queues whose check interval has elapsed (local clock); marks them as checked.
    pub fn sync_queues_due(&self) -> Vec<String> {
        let now = self.local_now_secs();
        let mut map = self.queues.lock().unwrap();
        let mut due = Vec::new();
        for (name, q) in map.iter_mut() {
            if !q.is_sync_queue() || q.completed_jobs.is_empty() {
                continue;
            }
            let interval = u64::from(q.config.sync_interval_secs.max(60));
            match q.last_sync_check {
                Some(last) if now < last + interval => {}
                Some(_) => {
                    q.last_sync_check = Some(now);
                    due.push(name.clone());
                }
                None => q.last_sync_check = Some(now), // first check one interval from now
            }
        }
        due
    }

    pub fn clock(&self) -> &Arc<dyn Clock> {
        &self.clock
    }

    /// Finds which queue an active job belongs to.
    pub fn find_queue_for_active_job(&self, job_id: &str) -> Option<String> {
        let map = self.queues.lock().unwrap();
        for (name, q) in map.iter() {
            if q.active_jobs.iter().any(|j| j == job_id) {
                return Some(name.clone());
            }
        }
        None
    }

    /// Finds which queue contains a job (active, queued, or completed).
    pub fn find_queue_for_job(&self, job_id: &str) -> Option<String> {
        let map = self.queues.lock().unwrap();
        for (name, q) in map.iter() {
            if q.active_jobs.iter().any(|j| j == job_id)
                || q.job_queue.iter().any(|j| j == job_id)
                || q.completed_jobs.iter().any(|j| j == job_id)
                || q.failed_jobs.iter().any(|j| j == job_id)
            {
                return Some(name.clone());
            }
        }
        None
    }

    /// Returns a snapshot of all queues and their configurations.
    pub fn list_queues(&self) -> Vec<NamedQueue> {
        let map = self.queues.lock().unwrap();
        map.values().cloned().collect()
    }

    /// Gets a cloned snapshot of a specific queue.
    pub fn get_queue(&self, name: &str) -> Option<NamedQueue> {
        let map = self.queues.lock().unwrap();
        map.get(name).cloned()
    }

    /// Returns the list of completed job IDs for a given queue.
    pub fn get_completed_jobs(&self, queue_name: &str) -> Option<Vec<String>> {
        let map = self.queues.lock().unwrap();
        map.get(queue_name).map(|q| q.completed_jobs.clone())
    }

    /// Returns all active and queued jobs for a queue in order.
    pub fn get_all_jobs(&self, queue_name: &str) -> Option<Vec<String>> {
        let map = self.queues.lock().ok()?;
        let q = map.get(queue_name)?;
        let mut all = Vec::new();
        all.extend(q.active_jobs.iter().cloned());
        all.extend(q.job_queue.iter().cloned());
        Some(all)
    }

    /// Re-enqueues a completed job when remote validator/content changes.
    /// Returns `(was_reenqueued, next_jobs_to_start)`.
    pub fn reenqueue_changed_job(&self, queue_name: &str, job_id: &str) -> (bool, Vec<String>) {
        let mut map = self.queues.lock().unwrap();
        if let Some(q) = map.get_mut(queue_name) {
            let readded = q.reenqueue_changed_job(job_id);
            let next_jobs = if q.is_running {
                q.pull_next_jobs()
            } else {
                Vec::new()
            };
            (readded, next_jobs)
        } else {
            (false, Vec::new())
        }
    }

    /// Creates or updates a named queue.
    pub fn create_or_update_queue(&self, name: &str, max_simultaneous: usize) {
        let mut map = self.queues.lock().unwrap();
        map.entry(name.to_string())
            .and_modify(|q| q.set_max_simultaneous(max_simultaneous))
            .or_insert_with(|| NamedQueue::new(name, max_simultaneous));
    }

    /// Configures complete schedule rules for a queue.
    pub fn configure_full_schedule(&self, queue_name: &str, config: QueueScheduleConfig) -> bool {
        let mut map = self.queues.lock().unwrap();
        if let Some(q) = map.get_mut(queue_name) {
            q.config = config;
            true
        } else {
            false
        }
    }

    /// Configures legacy schedule triggers and post-completion power action for a queue.
    pub fn configure_schedule(
        &self,
        queue_name: &str,
        start_at_sec: Option<u64>,
        stop_at_sec: Option<u64>,
        power_action: PowerAction,
    ) -> bool {
        let mut map = self.queues.lock().unwrap();
        if let Some(q) = map.get_mut(queue_name) {
            q.config.start_time_secs = start_at_sec;
            q.config.stop_time_secs = stop_at_sec.map(|s| s as u32);
            q.config.power_action = power_action;
            if start_at_sec.is_some() {
                q.config.schedule_type = ScheduleType::Daily;
            } else {
                q.config.schedule_type = ScheduleType::Manual;
            }
            true
        } else {
            false
        }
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

    /// Removes a job from a queue if present.
    pub fn remove_from_queue(&self, queue_name: &str, job_id: &str) -> bool {
        let mut map = self.queues.lock().unwrap();
        if let Some(q) = map.get_mut(queue_name) {
            if let Some(pos) = q.job_queue.iter().position(|j| j == job_id) {
                q.job_queue.remove(pos);
                return true;
            }
        }
        false
    }

    /// Reorders a job within a queue's pending items.
    pub fn reorder_queue_item(&self, queue_name: &str, job_id: &str, new_position: usize) -> bool {
        let mut map = self.queues.lock().unwrap();
        if let Some(q) = map.get_mut(queue_name) {
            q.reorder(job_id, new_position)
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
            q.manual_run = true;
            q.hold_until_window_end = false;
            q.pull_next_jobs()
        } else {
            Vec::new()
        }
    }

    /// Stops a queue: nothing new starts, and its running jobs go back to the front of the line.
    /// Returns those jobs; the caller pauses them. Inside a time window the window does not
    /// restart the queue until the window has ended.
    pub fn stop_queue(&self, queue_name: &str) -> Vec<String> {
        let mut map = self.queues.lock().unwrap();
        if let Some(q) = map.get_mut(queue_name) {
            q.hold_until_window_end = q.config.schedule_type != ScheduleType::Manual;
            q.halt()
        } else {
            Vec::new()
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

    /// Handles a job failure according to the queue's retry policy.
    /// Returns `(next_jobs_to_start, will_retry_this_job, optional_power_action)`.
    pub fn on_job_failed(
        &self,
        queue_name: &str,
        job_id: &str,
    ) -> (Vec<String>, bool, Option<PowerAction>) {
        let mut map = self.queues.lock().unwrap();
        if let Some(q) = map.get_mut(queue_name) {
            q.on_job_failed(job_id)
        } else {
            (Vec::new(), false, None)
        }
    }

    /// Evaluates scheduled triggers for all queues based on injected Clock time.
    /// Returns tick events containing jobs to start, queue stop notifications, and power actions.
    pub fn tick(&self) -> Vec<SchedulerTickEvent> {
        // Schedules are local wall-clock times.
        let now_secs = self.local_now_secs();
        let sec_of_day = (now_secs % 86400) as u32;
        let day_num = now_secs / 86400;
        let day_of_week = ((day_num + 4) % 7) as u8; // 1970-01-01 was a Thursday; 0 = Sun

        let mut events = Vec::new();
        let mut map = self.queues.lock().unwrap();

        for (qname, q) in map.iter_mut() {
            let mut stopped = false;
            let mut stopped_jobs = Vec::new();

            match q.config.schedule_type {
                ScheduleType::Manual => {
                    // Manual queues only start or stop explicitly
                }
                ScheduleType::Once => {
                    if !q.executed_once {
                        if let Some(start_epoch) = q.config.start_time_secs {
                            if now_secs >= start_epoch {
                                q.is_running = true;
                                q.executed_once = true;
                            }
                        }
                    }
                }
                ScheduleType::Daily => {
                    Self::evaluate_time_window(q, sec_of_day, day_num, (true, true), &mut stopped);
                }
                ScheduleType::Weekly => {
                    // A window that runs past midnight belongs to the day it opened on.
                    let today = (q.config.days_mask & (1 << day_of_week)) != 0;
                    let yesterday = (q.config.days_mask & (1 << ((day_of_week + 6) % 7))) != 0;
                    Self::evaluate_time_window(
                        q,
                        sec_of_day,
                        day_num,
                        (today, yesterday),
                        &mut stopped,
                    );
                }
            }
            if stopped {
                stopped_jobs = q.halt();
            }

            if q.is_running {
                let to_start = q.pull_next_jobs();
                if !to_start.is_empty() {
                    events.push(SchedulerTickEvent {
                        queue_name: qname.clone(),
                        started_jobs: to_start,
                        stopped: false,
                        stopped_jobs: Vec::new(),
                        power_action: None,
                    });
                }
            } else if stopped {
                events.push(SchedulerTickEvent {
                    queue_name: qname.clone(),
                    started_jobs: Vec::new(),
                    stopped: true,
                    stopped_jobs,
                    power_action: None,
                });
            }
        }

        events
    }

    /// Starts the queue when its window opens and stops it when the window closes.
    /// `days.0` / `days.1`: whether today / yesterday are in the weekday mask (the part of an
    /// overnight window after midnight belongs to yesterday). A manual run ignores the window until it drains; a manual
    /// stop inside the window holds until the window has ended.
    fn evaluate_time_window(
        q: &mut NamedQueue,
        sec_of_day: u32,
        day_num: u64,
        days: (bool, bool),
        stopped: &mut bool,
    ) {
        let Some(start_s) = q.config.start_time_secs else {
            return;
        };
        let start_sec = (start_s % 86400) as u32;
        let in_window = match q.config.stop_time_secs {
            Some(stop_sec) if stop_sec > start_sec => {
                sec_of_day >= start_sec && sec_of_day < stop_sec
            }
            Some(stop_sec) if stop_sec < start_sec => {
                sec_of_day >= start_sec || sec_of_day < stop_sec
            }
            Some(_) => false,
            // No stop time: start once per day when the start time is reached.
            None => sec_of_day >= start_sec && q.last_start_day != Some(day_num),
        };
        if !in_window {
            q.hold_until_window_end = false;
            let has_stop = q.config.stop_time_secs.is_some();
            if has_stop && q.is_running && !q.manual_run {
                *stopped = true;
            }
            return;
        }
        // Past midnight in an overnight window, the window opened yesterday.
        let window_day_allowed = if sec_of_day >= start_sec {
            days.0
        } else {
            days.1
        };
        if !window_day_allowed {
            if q.is_running && !q.manual_run && q.config.stop_time_secs.is_some() {
                *stopped = true;
            }
            return;
        }
        if !q.is_running && !q.hold_until_window_end {
            if q.config.stop_time_secs.is_none() {
                q.last_start_day = Some(day_num);
            }
            q.is_running = true;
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
