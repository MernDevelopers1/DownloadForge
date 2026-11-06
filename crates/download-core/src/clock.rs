//! Clock abstraction for deterministic time injection in the DownloadForge engine.
//!
//! # Architecture:
//! - In production, `SystemClock` queries `std::time::SystemTime::now()`.
//! - In tests, `TestClock` advances simulated time deterministically without `sleep()`.

use std::fmt::Debug;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub trait Clock: Send + Sync + Debug {
    /// Returns current SystemTime.
    fn now(&self) -> SystemTime;

    /// Returns current Unix epoch in seconds.
    fn now_secs(&self) -> u64 {
        self.now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or(Duration::ZERO)
            .as_secs()
    }

    /// Seconds since midnight (0 .. 86399).
    fn seconds_since_midnight(&self) -> u32 {
        (self.now_secs() % 86400) as u32
    }

    /// Day of week (0 = Sunday, 1 = Monday, ..., 6 = Saturday).
    /// Unix epoch 1970-01-01 was Thursday (4).
    fn day_of_week(&self) -> u8 {
        let days = self.now_secs() / 86400;
        ((days + 4) % 7) as u8
    }
}

/// Standard system wall clock for production.
#[derive(Debug, Default, Clone)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> SystemTime {
        SystemTime::now()
    }
}

/// In-memory controllable clock for deterministic fast-forward simulation.
#[derive(Debug)]
pub struct TestClock {
    epoch_secs: AtomicU64,
}

impl TestClock {
    pub fn new(initial_epoch_secs: u64) -> Self {
        Self {
            epoch_secs: AtomicU64::new(initial_epoch_secs),
        }
    }

    pub fn advance_secs(&self, secs: u64) {
        self.epoch_secs.fetch_add(secs, Ordering::SeqCst);
    }

    pub fn set_secs(&self, secs: u64) {
        self.epoch_secs.store(secs, Ordering::SeqCst);
    }
}

impl Clock for TestClock {
    fn now(&self) -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(self.now_secs())
    }

    fn now_secs(&self) -> u64 {
        self.epoch_secs.load(Ordering::SeqCst)
    }
}
