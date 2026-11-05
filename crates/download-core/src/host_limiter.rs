//! DownloadForge Per-Server Connection Limiter
//!
//! Caps the number of simultaneous connections to one `host:port` across all active jobs.
//! The limit is read on every acquire, so raising *or lowering* it at runtime takes effect for
//! the next connection (a fixed-size semaphore could only ever grow).

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use tokio::sync::Notify;

#[derive(Debug, Default)]
struct Inner {
    active: Mutex<HashMap<String, usize>>,
    released: Notify,
}

/// Manages per-server connection limits across all jobs.
#[derive(Debug, Clone)]
pub struct HostLimiter {
    max_per_host: Arc<AtomicUsize>,
    inner: Arc<Inner>,
}

/// One connection slot; released on drop.
#[derive(Debug)]
pub struct HostPermit {
    host: String,
    inner: Arc<Inner>,
}

impl Drop for HostPermit {
    fn drop(&mut self) {
        let mut map = self.inner.active.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(n) = map.get_mut(&self.host) {
            *n = n.saturating_sub(1);
            if *n == 0 {
                map.remove(&self.host);
            }
        }
        drop(map);
        self.inner.released.notify_waiters();
    }
}

impl HostLimiter {
    /// Creates a new `HostLimiter` with the given limit per host (0 = unlimited).
    pub fn new(max_per_host: usize) -> Self {
        Self {
            max_per_host: Arc::new(AtomicUsize::new(max_per_host)),
            inner: Arc::new(Inner::default()),
        }
    }

    /// Sets the maximum concurrent connections per host (0 = unlimited).
    pub fn set_limit(&self, limit: usize) {
        self.max_per_host.store(limit, Ordering::SeqCst);
        // Waiters re-check against the new limit.
        self.inner.released.notify_waiters();
    }

    /// Returns the current maximum concurrent connections per host (0 = unlimited).
    pub fn get_limit(&self) -> usize {
        self.max_per_host.load(Ordering::Relaxed)
    }

    /// Number of connections currently held for `host` (for tests and diagnostics).
    pub fn active(&self, host: &str) -> usize {
        let map = self.inner.active.lock().unwrap_or_else(|p| p.into_inner());
        map.get(host).copied().unwrap_or(0)
    }

    /// Waits for a connection slot for `host`. Every slot is counted, also while the limit is
    /// 0 (unlimited), so that a later lower limit accounts for connections already open.
    pub async fn acquire(&self, host: &str) -> HostPermit {
        loop {
            let notified = self.inner.released.notified();
            tokio::pin!(notified);
            // Register before checking so a release between the check and the await is not lost.
            notified.as_mut().enable();
            {
                let mut map = self.inner.active.lock().unwrap_or_else(|p| p.into_inner());
                let limit = self.get_limit();
                let n = map.entry(host.to_string()).or_insert(0);
                if limit == 0 || *n < limit {
                    *n += 1;
                    return HostPermit {
                        host: host.to_string(),
                        inner: Arc::clone(&self.inner),
                    };
                }
            }
            notified.await;
        }
    }
}

/// Extracts the server host key (`host:port`) from a URL string for per-server connection accounting.
pub fn server_host_key(url_str: &str) -> String {
    if let Ok(parsed) = reqwest::Url::parse(url_str) {
        if let Some(host) = parsed.host_str() {
            let port = parsed.port_or_known_default().unwrap_or(80);
            return format!("{}:{}", host.to_ascii_lowercase(), port);
        }
    }
    url_str.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[tokio::test]
    async fn lowering_the_limit_applies_to_existing_hosts() {
        let l = HostLimiter::new(4);
        let held: Vec<_> = futures_util::future::join_all((0..3).map(|_| l.acquire("h:1"))).await;
        assert_eq!(l.active("h:1"), 3);

        // Lower to 2 while 3 are open: a new connection must wait until two have closed.
        l.set_limit(2);
        let l2 = l.clone();
        let waiter = tokio::spawn(async move { l2.acquire("h:1").await });
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(!waiter.is_finished(), "limit 2 with 3 open must block");

        let mut held = held;
        held.pop();
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(!waiter.is_finished(), "2 open, limit 2: still blocked");
        held.pop();
        let p = tokio::time::timeout(Duration::from_secs(1), waiter)
            .await
            .expect("slot freed")
            .unwrap();
        assert_eq!(l.active("h:1"), 2);
        drop(p);
        drop(held);
        assert_eq!(l.active("h:1"), 0);
    }

    #[tokio::test]
    async fn unlimited_then_limited_counts_open_connections() {
        let l = HostLimiter::new(0);
        let _a = l.acquire("h:1").await;
        let _b = l.acquire("h:1").await;
        l.set_limit(2);
        let r = tokio::time::timeout(Duration::from_millis(50), l.acquire("h:1")).await;
        assert!(r.is_err(), "two already open under 'unlimited' must count");
    }
}
