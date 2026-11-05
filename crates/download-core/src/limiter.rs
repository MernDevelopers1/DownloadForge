//! Token-bucket bandwidth limiter shared by every worker of a job (or of the whole engine).

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;

/// Token-bucket bandwidth rate limiter.
///
/// Supports dynamic runtime adjustment of rate in KB/s.
/// A rate limit of 0 means unlimited (zero throttling overhead).
///
/// Workers reserve bandwidth on a virtual clock: a reservation that cannot be served from the
/// bucket pushes `last_update` into the future and sleeps until then. Changing the limit resets
/// the clock and wakes every sleeper, so a new limit (in particular "unlimited") takes effect
/// immediately instead of after reservations made under the old rate have expired.
#[derive(Debug)]
pub struct RateLimiter {
    kbps: AtomicU64,
    state: Mutex<LimiterState>,
    changed: Notify,
}

#[derive(Debug)]
struct LimiterState {
    tokens: f64,
    last_update: Instant,
}

impl Default for RateLimiter {
    fn default() -> Self {
        Self::new(0)
    }
}

impl RateLimiter {
    pub fn new(kbps: u64) -> Self {
        Self {
            kbps: AtomicU64::new(kbps),
            state: Mutex::new(LimiterState {
                tokens: 0.0,
                last_update: Instant::now(),
            }),
            changed: Notify::new(),
        }
    }

    pub fn set_limit(&self, kbps: u64) {
        let old = self.kbps.swap(kbps, Ordering::SeqCst);
        if old == kbps {
            return;
        }
        if let Ok(mut st) = self.state.lock() {
            st.tokens = 0.0;
            st.last_update = Instant::now();
        }
        self.changed.notify_waiters();
    }

    pub fn limit(&self) -> u64 {
        self.kbps.load(Ordering::Relaxed)
    }

    /// Acquires bandwidth permission for `bytes`. Call it before claiming a range and never
    /// while holding `Transfer::write_gate` (contract A5.10). Returns early on cancellation or
    /// when the limit is changed while waiting.
    pub async fn acquire(&self, bytes: usize, cancel: Option<&CancellationToken>) {
        let limit_kbps = self.kbps.load(Ordering::Relaxed);
        if limit_kbps == 0 || bytes == 0 {
            return;
        }

        let target_bps = (limit_kbps as f64) * 1024.0;
        // Keep the burst window small (10 ms, at least 16 KiB) so short transfers do not overshoot.
        let max_burst = (target_bps * 0.01).max(16.0 * 1024.0);

        let sleep_dur = {
            let mut state = self.state.lock().unwrap_or_else(|p| p.into_inner());
            let now = Instant::now();

            if now > state.last_update {
                let elapsed = (now - state.last_update).as_secs_f64();
                state.tokens = (state.tokens + elapsed * target_bps).min(max_burst);
                state.last_update = now;
            }

            if state.tokens >= bytes as f64 {
                state.tokens -= bytes as f64;
                Duration::ZERO
            } else {
                let needed = (bytes as f64) - state.tokens;
                state.tokens = 0.0;
                let scheduled_time =
                    state.last_update + Duration::from_secs_f64(needed / target_bps);
                state.last_update = scheduled_time;
                scheduled_time.saturating_duration_since(now)
            }
        };

        if sleep_dur.is_zero() {
            return;
        }
        let changed = self.changed.notified();
        match cancel {
            Some(token) => tokio::select! {
                _ = token.cancelled() => {}
                _ = changed => {}
                _ = tokio::time::sleep(sleep_dur) => {}
            },
            None => tokio::select! {
                _ = changed => {}
                _ = tokio::time::sleep(sleep_dur) => {}
            },
        }
    }
}
