//! Bounded exponential back-off for transient network and server failures.

use std::time::Duration;

#[derive(Debug, Clone)]
pub struct RetryPolicy {
    /// Attempts per segment *without progress*; the counter resets whenever bytes arrive.
    pub max_attempts: u32,
    pub base_delay: Duration,
    pub max_delay: Duration,
    /// Longest `Retry-After` the engine is willing to honour before giving up.
    pub max_retry_after: Duration,
}

impl Default for RetryPolicy {
    fn default() -> Self {
        Self {
            max_attempts: 8,
            base_delay: Duration::from_millis(250),
            max_delay: Duration::from_secs(30),
            max_retry_after: Duration::from_secs(120),
        }
    }
}

impl RetryPolicy {
    /// Delay before retry number `attempt` (1-based). Returns `None` when attempts are exhausted
    /// or the server asks us to wait longer than we accept.
    pub fn delay(&self, attempt: u32, retry_after: Option<Duration>) -> Option<Duration> {
        if attempt > self.max_attempts {
            return None;
        }
        if let Some(ra) = retry_after {
            return (ra <= self.max_retry_after).then_some(ra);
        }
        let exp = self
            .base_delay
            .saturating_mul(1u32 << (attempt - 1).min(16));
        let capped = exp.min(self.max_delay);
        // Deterministic jitter (0–25 %) derived from the attempt number, avoiding a RNG dependency.
        let jitter = capped.mul_f64(((attempt as f64 * 0.618_034) % 1.0) * 0.25);
        Some(capped + jitter)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exponential_and_capped() {
        let p = RetryPolicy::default();
        let d1 = p.delay(1, None).unwrap();
        let d3 = p.delay(3, None).unwrap();
        assert!(d1 >= Duration::from_millis(250) && d1 < Duration::from_millis(320));
        assert!(d3 >= Duration::from_secs(1));
        assert!(p.delay(8, None).unwrap() <= Duration::from_secs(38));
        assert!(p.delay(9, None).is_none());
    }

    #[test]
    fn honours_retry_after() {
        let p = RetryPolicy::default();
        assert_eq!(
            p.delay(1, Some(Duration::from_secs(5))),
            Some(Duration::from_secs(5))
        );
        assert_eq!(p.delay(1, Some(Duration::from_secs(600))), None);
    }
}
