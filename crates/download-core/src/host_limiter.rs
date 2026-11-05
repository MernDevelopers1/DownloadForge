//! DownloadForge Per-Server Connection Limiter
//!
//! Provides a semaphore per host authority across all active download jobs.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

/// Manages per-server connection limits across all jobs.
#[derive(Debug, Clone)]
pub struct HostLimiter {
    max_per_host: Arc<AtomicUsize>,
    hosts: Arc<Mutex<HashMap<String, Arc<Semaphore>>>>,
}

impl HostLimiter {
    /// Creates a new `HostLimiter` with the given limit per host (0 = unlimited).
    pub fn new(max_per_host: usize) -> Self {
        Self {
            max_per_host: Arc::new(AtomicUsize::new(max_per_host)),
            hosts: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    /// Sets the maximum concurrent connections per host (0 = unlimited).
    pub fn set_limit(&self, limit: usize) {
        let old = self.max_per_host.swap(limit, Ordering::SeqCst);
        if limit > old && old > 0 {
            let add = limit - old;
            let hosts = self.hosts.lock().unwrap();
            for sem in hosts.values() {
                sem.add_permits(add);
            }
        }
    }

    /// Returns the current maximum concurrent connections per host (0 = unlimited).
    pub fn get_limit(&self) -> usize {
        self.max_per_host.load(Ordering::Relaxed)
    }

    /// Acquires a connection permit for the given host.
    /// Returns `None` if unlimited (0), or `Some(OwnedSemaphorePermit)` on success.
    pub async fn acquire(&self, host: &str) -> Option<OwnedSemaphorePermit> {
        let limit = self.get_limit();
        if limit == 0 {
            return None;
        }

        let sem = {
            let mut map = self.hosts.lock().unwrap();
            map.entry(host.to_string())
                .or_insert_with(|| Arc::new(Semaphore::new(limit)))
                .clone()
        };

        sem.acquire_owned().await.ok()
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
