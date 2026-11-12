//! DownloadForge Logging: Tracing subscriber with URL redaction writing to `<data_dir>/logs`.

use std::fs::{create_dir_all, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::SystemTime;
use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id, Record};
use tracing::{Event, Level, Metadata, Subscriber};
use url::Url;

/// Redacts credentials, tokens, query parameters and fragments from a URL for privacy.
pub fn redact_url(raw: &str) -> String {
    if let Ok(mut parsed) = Url::parse(raw) {
        if parsed.password().is_some() {
            let _ = parsed.set_password(Some("REDACTED"));
        }
        if !parsed.username().is_empty() && parsed.username().len() > 16 {
            let _ = parsed.set_username("REDACTED");
        }
        if parsed.query().is_some() {
            parsed.set_query(Some("REDACTED"));
        }
        parsed.set_fragment(None);
        parsed.to_string()
    } else {
        // Fallback for non-standard or malformed URLs
        let no_query = raw.split('?').next().unwrap_or(raw);
        let no_frag = no_query.split('#').next().unwrap_or(no_query);
        no_frag.to_string()
    }
}

/// Visitor that collects formatted event fields and redacts detected URLs.
/// Redacts every http(s)/ftp URL inside a log message (passwords, query tokens).
pub fn redact_urls_in(message: &str) -> String {
    message
        .split(' ')
        .map(|w| {
            let lower = w.to_ascii_lowercase();
            if lower.starts_with("http://")
                || lower.starts_with("https://")
                || lower.starts_with("ftp://")
                || lower.starts_with("ftps://")
            {
                redact_url(w)
            } else {
                w.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

struct MessageVisitor {
    message: String,
}

impl MessageVisitor {
    fn new() -> Self {
        Self {
            message: String::new(),
        }
    }
}

impl Visit for MessageVisitor {
    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        let val_str = format!("{:?}", value);
        if field.name() == "message" {
            // Check if string contains quotes from Debug
            let trimmed = val_str.trim_matches('"');
            self.message.push_str(trimmed);
        } else {
            if !self.message.is_empty() {
                self.message.push(' ');
            }
            self.message.push_str(field.name());
            self.message.push('=');
            self.message.push_str(&val_str);
        }
    }

    fn record_str(&mut self, field: &Field, value: &str) {
        if field.name() == "message" {
            self.message.push_str(value);
        } else {
            if !self.message.is_empty() {
                self.message.push(' ');
            }
            self.message.push_str(field.name());
            self.message.push('=');
            self.message.push_str(value);
        }
    }
}

/// A lightweight, robust tracing subscriber that logs to `<data_dir>/logs/downloadforge.log`.
pub struct DownloadForgeSubscriber {
    file: Mutex<Option<File>>,
    max_level: Level,
    next_id: AtomicU64,
}

impl DownloadForgeSubscriber {
    pub fn new(log_path: Option<PathBuf>, max_level: Level) -> Self {
        let file = log_path.and_then(|p| {
            if let Some(parent) = p.parent() {
                let _ = create_dir_all(parent);
            }
            OpenOptions::new().create(true).append(true).open(p).ok()
        });
        Self {
            file: Mutex::new(file),
            max_level,
            next_id: AtomicU64::new(1),
        }
    }
}

impl Subscriber for DownloadForgeSubscriber {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        metadata.level() <= &self.max_level
    }

    fn new_span(&self, _span: &Attributes<'_>) -> Id {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        Id::from_u64(id)
    }

    fn record(&self, _span: &Id, _values: &Record<'_>) {}
    fn record_follows_from(&self, _span: &Id, _follows: &Id) {}

    fn event(&self, event: &Event<'_>) {
        if !self.enabled(event.metadata()) {
            return;
        }

        let mut visitor = MessageVisitor::new();
        event.record(&mut visitor);

        let now = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();

        let message = redact_urls_in(&visitor.message);
        let line = format!(
            "[{}] [{}] [{}] {}\n",
            now,
            event.metadata().level(),
            event.metadata().target(),
            message
        );
        // Warnings and errors also go to stderr, as the eprintln! calls they replaced did (the
        // browser bridge's stderr lands in the system journal).
        if *event.metadata().level() <= Level::WARN {
            eprint!("{line}");
        }

        if let Ok(mut guard) = self.file.lock() {
            if let Some(f) = guard.as_mut() {
                let _ = f.write_all(line.as_bytes());
                let _ = f.flush();
            }
        }
    }

    fn enter(&self, _span: &Id) {}
    fn exit(&self, _span: &Id) {}
}

static INIT_LOGGER: std::sync::Once = std::sync::Once::new();

/// Initializes the global tracing subscriber pointing to `<data_dir>/logs/downloadforge.log`.
pub fn init_logging(data_dir: &Path) {
    INIT_LOGGER.call_once(|| {
        let log_dir = data_dir.join("logs");
        let log_file = log_dir.join("downloadforge.log");
        // Keep one previous file; start a new one past 5 MiB.
        if std::fs::metadata(&log_file).is_ok_and(|m| m.len() > 5 * 1024 * 1024) {
            let _ = std::fs::rename(&log_file, log_dir.join("downloadforge.log.1"));
        }
        // INFO: DEBUG let the HTTP stack write a line per pooled connection (10k lines a video).
        let subscriber = DownloadForgeSubscriber::new(Some(log_file), Level::INFO);
        let _ = tracing::subscriber::set_global_default(subscriber);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_url_redaction() {
        let raw = "https://alice:secretpassword@cdn.example.com/videos/stream.mp4?token=abc123xyz&exp=9999#segment1";
        let redacted = redact_url(raw);
        assert!(!redacted.contains("secretpassword"));
        assert!(!redacted.contains("abc123xyz"));
        assert!(!redacted.contains("segment1"));
        assert_eq!(
            redacted,
            "https://alice:REDACTED@cdn.example.com/videos/stream.mp4?REDACTED"
        );

        let plain = "http://example.com/file.zip";
        assert_eq!(redact_url(plain), "http://example.com/file.zip");
    }
}
