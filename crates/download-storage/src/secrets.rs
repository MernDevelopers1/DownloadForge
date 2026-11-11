//! Secrets (P7-5): Site Manager and proxy passwords live in the OS keyring, never in SQLite,
//! logs or test fixtures.
//!
//! Linux uses the freedesktop Secret Service (GNOME Keyring / KWallet) through `keyring-core`.
//! Keyring calls can block (D-Bus, an unlock prompt), and zbus's blocking API must not run on a
//! Tokio thread, so every call goes to one dedicated thread.
//!
//! Tests and CI set `DOWNLOADFORGE_SECRET_STORE=memory`: a process-wide in-memory store, so a
//! simulated restart still finds its secrets and the user's real keyring is never touched.

use std::collections::HashMap;
use std::sync::mpsc;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

/// Service name under which DownloadForge entries appear in the keyring.
pub const SERVICE: &str = "DownloadForge";

/// Key for a Site Manager password.
pub fn site_key(pattern: &str) -> String {
    format!("site:{pattern}")
}

/// Key for the proxy password.
pub const PROXY_KEY: &str = "proxy";

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SecretError {
    #[error("no system keyring is available: {0}")]
    Unavailable(String),
    #[error("keyring error: {0}")]
    Backend(String),
}

pub trait SecretStore: Send + Sync {
    fn get(&self, key: &str) -> Result<Option<String>, SecretError>;
    fn set(&self, key: &str, value: &str) -> Result<(), SecretError>;
    fn delete(&self, key: &str) -> Result<(), SecretError>;
    /// Human-readable backend name ("Secret Service", "memory").
    fn backend(&self) -> &'static str;
}

/// Picks the store: memory when `DOWNLOADFORGE_SECRET_STORE=memory`, else the OS keyring.
pub fn default_store() -> Arc<dyn SecretStore> {
    if let Ok(v) = std::env::var("DOWNLOADFORGE_SECRET_STORE") {
        if v.eq_ignore_ascii_case("memory") {
            return Arc::new(MemoryStore::shared());
        }
        // Test hook (P9-0 keyring tests); never in a release build.
        #[cfg(debug_assertions)]
        if v.starts_with("slow:") {
            let ms: u64 = v.strip_prefix("slow:").unwrap().parse().unwrap_or(2000);
            return Arc::new(SlowMemoryStore::new(Duration::from_millis(ms)));
        }
    }
    Arc::new(KeyringStore::new())
}

/// A wrapper around MemoryStore that introduces an artificial latency,
/// useful for testing that UI-facing functions never block on the keyring.
#[derive(Clone)]
pub struct SlowMemoryStore {
    delay: Duration,
    inner: MemoryStore,
}

impl SlowMemoryStore {
    pub fn new(delay: Duration) -> Self {
        Self {
            delay,
            inner: MemoryStore::shared(),
        }
    }
}

impl SecretStore for SlowMemoryStore {
    fn get(&self, key: &str) -> Result<Option<String>, SecretError> {
        std::thread::sleep(self.delay);
        self.inner.get(key)
    }
    fn set(&self, key: &str, value: &str) -> Result<(), SecretError> {
        std::thread::sleep(self.delay);
        self.inner.set(key, value)
    }
    fn delete(&self, key: &str) -> Result<(), SecretError> {
        std::thread::sleep(self.delay);
        self.inner.delete(key)
    }
    fn backend(&self) -> &'static str {
        "slow_memory"
    }
}

/// In-memory store; [`MemoryStore::shared`] is one map per process (survives an engine restart
/// inside the same test, as the real keyring would).
#[derive(Clone, Default)]
pub struct MemoryStore {
    map: Arc<Mutex<HashMap<String, String>>>,
}

impl MemoryStore {
    pub fn shared() -> Self {
        static SHARED: OnceLock<MemoryStore> = OnceLock::new();
        SHARED.get_or_init(MemoryStore::default).clone()
    }
}

impl SecretStore for MemoryStore {
    fn get(&self, key: &str) -> Result<Option<String>, SecretError> {
        Ok(self.map.lock().unwrap().get(key).cloned())
    }
    fn set(&self, key: &str, value: &str) -> Result<(), SecretError> {
        self.map
            .lock()
            .unwrap()
            .insert(key.to_string(), value.to_string());
        Ok(())
    }
    fn delete(&self, key: &str) -> Result<(), SecretError> {
        self.map.lock().unwrap().remove(key);
        Ok(())
    }
    fn backend(&self) -> &'static str {
        "memory"
    }
}

enum Op {
    Get(String, mpsc::Sender<Result<Option<String>, SecretError>>),
    Set(String, String, mpsc::Sender<Result<(), SecretError>>),
    Delete(String, mpsc::Sender<Result<(), SecretError>>),
}

/// The OS keyring, served by one dedicated thread.
pub struct KeyringStore {
    tx: Mutex<mpsc::Sender<Op>>,
}

impl KeyringStore {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel::<Op>();
        std::thread::Builder::new()
            .name("df-keyring".into())
            .spawn(move || keyring_thread(rx))
            .expect("spawn keyring thread");
        Self { tx: Mutex::new(tx) }
    }

    fn call<T>(
        &self,
        make: impl FnOnce(mpsc::Sender<Result<T, SecretError>>) -> Op,
    ) -> Result<T, SecretError> {
        let (tx, rx) = mpsc::channel();
        self.tx
            .lock()
            .unwrap()
            .send(make(tx))
            .map_err(|_| SecretError::Unavailable("keyring thread stopped".into()))?;
        rx.recv()
            .map_err(|_| SecretError::Unavailable("keyring thread stopped".into()))?
    }
}

impl Default for KeyringStore {
    fn default() -> Self {
        Self::new()
    }
}

impl SecretStore for KeyringStore {
    fn get(&self, key: &str) -> Result<Option<String>, SecretError> {
        self.call(|tx| Op::Get(key.to_string(), tx))
    }
    fn set(&self, key: &str, value: &str) -> Result<(), SecretError> {
        self.call(|tx| Op::Set(key.to_string(), value.to_string(), tx))
    }
    fn delete(&self, key: &str) -> Result<(), SecretError> {
        self.call(|tx| Op::Delete(key.to_string(), tx))
    }
    fn backend(&self) -> &'static str {
        "Secret Service"
    }
}

fn keyring_thread(rx: mpsc::Receiver<Op>) {
    let ready = init_backend();
    for op in rx {
        match op {
            Op::Get(key, reply) => {
                let r = ready.clone().and_then(|_| {
                    match keyring_core::Entry::new(SERVICE, &key).and_then(|e| e.get_password()) {
                        Ok(p) => Ok(Some(p)),
                        Err(keyring_core::Error::NoEntry) => Ok(None),
                        Err(e) => Err(SecretError::Backend(e.to_string())),
                    }
                });
                let _ = reply.send(r);
            }
            Op::Set(key, value, reply) => {
                let r = ready.clone().and_then(|_| {
                    keyring_core::Entry::new(SERVICE, &key)
                        .and_then(|e| e.set_password(&value))
                        .map_err(|e| SecretError::Backend(e.to_string()))
                });
                let _ = reply.send(r);
            }
            Op::Delete(key, reply) => {
                let r = ready.clone().and_then(|_| {
                    match keyring_core::Entry::new(SERVICE, &key)
                        .and_then(|e| e.delete_credential())
                    {
                        Ok(()) | Err(keyring_core::Error::NoEntry) => Ok(()),
                        Err(e) => Err(SecretError::Backend(e.to_string())),
                    }
                });
                let _ = reply.send(r);
            }
        }
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
fn init_backend() -> Result<(), SecretError> {
    static INIT: OnceLock<Result<(), SecretError>> = OnceLock::new();
    INIT.get_or_init(|| {
        let store = zbus_secret_service_keyring_store::Store::new()
            .map_err(|e| SecretError::Unavailable(e.to_string()))?;
        keyring_core::set_default_store(store);
        Ok(())
    })
    .clone()
}

#[cfg(not(all(unix, not(target_os = "macos"))))]
fn init_backend() -> Result<(), SecretError> {
    Err(SecretError::Unavailable(
        "no keyring backend for this platform yet (Phase 9)".into(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_store_round_trip_and_shared_instance() {
        let a = MemoryStore::shared();
        a.set("site:test.example", "pw").unwrap();
        assert_eq!(
            MemoryStore::shared()
                .get("site:test.example")
                .unwrap()
                .as_deref(),
            Some("pw")
        );
        a.delete("site:test.example").unwrap();
        assert_eq!(a.get("site:test.example").unwrap(), None);
    }

    /// Talks to the real Secret Service with a throwaway entry. Ignored by default (CI has no
    /// session keyring); run with `--ignored` on a desktop.
    #[test]
    #[ignore]
    fn os_keyring_round_trip() {
        let k = KeyringStore::new();
        let key = format!("test:{}", std::process::id());
        k.set(&key, "s3cr3t").expect("set");
        assert_eq!(k.get(&key).unwrap().as_deref(), Some("s3cr3t"));
        k.delete(&key).unwrap();
        assert_eq!(k.get(&key).unwrap(), None);
    }

    /// The keyring works from inside a Tokio runtime too (calls go to the dedicated thread).
    #[tokio::test(flavor = "multi_thread")]
    #[ignore]
    async fn os_keyring_from_async_context() {
        let k = KeyringStore::new();
        let key = format!("test-async:{}", std::process::id());
        k.set(&key, "x").unwrap();
        assert_eq!(k.get(&key).unwrap().as_deref(), Some("x"));
        k.delete(&key).unwrap();
    }
}
