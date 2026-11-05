use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};
use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;

/// Token-bucket bandwidth rate limiter.
///
/// Supports dynamic runtime adjustment of rate in KB/s.
/// A rate limit of 0 means unlimited (zero throttling overhead).
#[derive(Debug)]
pub struct RateLimiter {
    kbps: AtomicU64,
    state: Mutex<LimiterState>,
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
        }
    }

    pub fn set_limit(&self, kbps: u64) {
        self.kbps.store(kbps, Ordering::SeqCst);
    }

    pub fn limit(&self) -> u64 {
        self.kbps.load(Ordering::Relaxed)
    }

    /// Acquires bandwidth permission for `bytes` before writing or claiming.
    /// Sleeps if the bucket does not have enough tokens.
    /// If `cancel` is provided and cancelled, returns early.
    pub async fn acquire(&self, bytes: usize, cancel: Option<&CancellationToken>) {
        let limit_kbps = self.kbps.load(Ordering::Relaxed);
        if limit_kbps == 0 || bytes == 0 {
            return;
        }

        let target_bps = (limit_kbps as f64) * 1024.0;
        // Keep burst window small (e.g. 10ms or at least 16 KiB) to prevent rate overshoot on short downloads
        let max_burst = (target_bps * 0.01).max(16.0 * 1024.0);

        let sleep_dur = {
            let mut state = self.state.lock().await;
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
                let wait_secs = needed / target_bps;
                let wait_dur = Duration::from_secs_f64(wait_secs);

                let scheduled_time = state.last_update + wait_dur;
                state.last_update = scheduled_time;

                scheduled_time.saturating_duration_since(now)
            }
        };

        if !sleep_dur.is_zero() {
            if let Some(token) = cancel {
                tokio::select! {
                    _ = token.cancelled() => {}
                    _ = tokio::time::sleep(sleep_dur) => {}
                }
            } else {
                tokio::time::sleep(sleep_dur).await;
            }
        }
    }
}
