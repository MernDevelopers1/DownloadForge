//! DownloadForge Storage: SQLite ACID persistence with WAL mode and crash recovery.

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::path::Path;
use thiserror::Error;

pub mod secrets;
pub mod settings;
pub use settings::{SettingError, TypedSettings};

#[derive(Error, Debug)]
pub enum StorageError {
    #[error("SQLite error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("Serialization error: {0}")]
    Serialization(#[from] serde_json::Error),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

/// The kind of download being processed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DownloadKind {
    Plain,
    Adaptive,
    Sabr,
    Hls,
    Dash,
    Ftp,
}

impl DownloadKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            DownloadKind::Plain => "plain",
            DownloadKind::Adaptive => "adaptive",
            DownloadKind::Sabr => "sabr",
            DownloadKind::Hls => "hls",
            DownloadKind::Dash => "dash",
            DownloadKind::Ftp => "ftp",
        }
    }

    pub fn from_str_opt(s: &str) -> Option<Self> {
        match s {
            "plain" => Some(DownloadKind::Plain),
            "adaptive" => Some(DownloadKind::Adaptive),
            "sabr" => Some(DownloadKind::Sabr),
            "hls" => Some(DownloadKind::Hls),
            "dash" => Some(DownloadKind::Dash),
            "ftp" => Some(DownloadKind::Ftp),
            _ => None,
        }
    }
}

/// Download record representing a persisted job in SQLite.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DownloadRecord {
    pub id: String,
    pub kind: DownloadKind,
    pub parent_id: Option<String>,
    pub url: String,
    pub filename: String,
    pub directory: String,
    pub category: String,
    pub connections: u32,
    pub total_bytes: Option<u64>,
    pub status: String,
    pub validator: Option<String>,
    pub ranges: bool,
    pub safe_headers_json: String,
    pub public_only: bool,
    pub error_code: Option<String>,
    pub error_message: Option<String>,
    pub final_path: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    pub completed_at: Option<String>,
    pub speed_limit: u64,
    pub file_exists_policy: Option<String>,
    pub queue_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QueueRecord {
    pub name: String,
    pub schedule_type: i32,
    pub start_time_secs: Option<u64>,
    pub stop_time_secs: Option<u32>,
    pub days_mask: u32,
    pub max_simultaneous: u32,
    pub retry_count: u32,
    pub power_action: i32,
    pub is_sync: bool,
    pub sync_interval_secs: u32,
    pub is_running: bool,
}

/// Segment progress record for dynamic chunking state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SegmentRecord {
    pub download_id: String,
    pub idx: u32,
    pub start: u64,
    pub end: u64,
    pub downloaded: u64,
    pub done: bool,
}

/// Diagnostic connection/download attempt entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttemptRecord {
    pub download_id: String,
    pub at: String,
    pub code: String,
    pub message: String,
}

/// Site Login / Credential entry stored in SQLite.
/// (job id, format, kbps, title) of a conversion waiting for its download (P7-7).
pub type PendingConversion = (String, String, u32, Option<String>);

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SiteCredential {
    pub pattern: String,
    pub username: String,
    pub password: String,
    pub custom_headers_json: Option<String>,
    pub allow_unencrypted_http: bool,
}

pub struct Storage {
    conn: Connection,
}

impl Storage {
    pub fn open<P: AsRef<Path>>(path: P) -> Result<Self, StorageError> {
        let conn = Connection::open(path)?;
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA busy_timeout = 5000;
             PRAGMA synchronous = NORMAL;
             PRAGMA foreign_keys = ON;
             PRAGMA secure_delete = ON;",
        )?;

        run_migrations(&conn)?;

        Ok(Self { conn })
    }

    pub fn connection(&self) -> &Connection {
        &self.conn
    }

    pub fn connection_mut(&mut self) -> &mut Connection {
        &mut self.conn
    }

    /// Upserts a download record in the database.
    ///
    /// `category` and `created_at` are written on insert only: they belong to the user (set via
    /// `set_category`) and to the first insert, and the engine's snapshots must not reset them.
    pub fn upsert_download(&self, record: &DownloadRecord) -> Result<(), StorageError> {
        // speed_limit, file_exists_policy and queue_name are user-owned (A5.11): written on insert
        // only, then changed through set_job_overrides(); engine snapshots never overwrite them.
        self.conn.execute(
            "INSERT INTO downloads (
                id, kind, parent_id, url, filename, directory, category,
                connections, total_bytes, status, validator, ranges,
                safe_headers_json, public_only, error_code, error_message,
                final_path, created_at, updated_at, completed_at,
                speed_limit, file_exists_policy, queue_name
            ) VALUES (
                ?1, ?2, ?3, ?4, ?5, ?6, ?7,
                ?8, ?9, ?10, ?11, ?12,
                ?13, ?14, ?15, ?16,
                ?17, ?18, ?19, ?20,
                ?21, ?22, ?23
            ) ON CONFLICT(id) DO UPDATE SET
                kind = excluded.kind,
                parent_id = COALESCE(excluded.parent_id, downloads.parent_id),
                url = excluded.url,
                filename = excluded.filename,
                directory = excluded.directory,
                connections = excluded.connections,
                total_bytes = excluded.total_bytes,
                status = excluded.status,
                validator = excluded.validator,
                ranges = excluded.ranges,
                safe_headers_json = excluded.safe_headers_json,
                public_only = excluded.public_only,
                error_code = excluded.error_code,
                error_message = excluded.error_message,
                final_path = excluded.final_path,
                updated_at = excluded.updated_at,
                completed_at = excluded.completed_at;",
            params![
                record.id,
                record.kind.as_str(),
                record.parent_id,
                record.url,
                record.filename,
                record.directory,
                record.category,
                record.connections as i64,
                record.total_bytes.map(|v| v as i64),
                record.status,
                record.validator,
                if record.ranges { 1i64 } else { 0i64 },
                record.safe_headers_json,
                if record.public_only { 1i64 } else { 0i64 },
                record.error_code,
                record.error_message,
                record.final_path,
                record.created_at,
                record.updated_at,
                record.completed_at,
                record.speed_limit as i64,
                record.file_exists_policy,
                record.queue_name,
            ],
        )?;
        Ok(())
    }

    /// Atomically replaces all segments for a download.
    pub fn replace_segments(
        &mut self,
        download_id: &str,
        segments: &[SegmentRecord],
    ) -> Result<(), StorageError> {
        let tx = self.conn.transaction()?;
        tx.execute(
            "DELETE FROM segments WHERE download_id = ?1;",
            params![download_id],
        )?;

        {
            let mut stmt = tx.prepare(
                "INSERT INTO segments (download_id, idx, start, end, downloaded, done)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6);",
            )?;

            for seg in segments {
                stmt.execute(params![
                    seg.download_id,
                    seg.idx as i64,
                    seg.start as i64,
                    seg.end as i64,
                    seg.downloaded as i64,
                    if seg.done { 1i64 } else { 0i64 },
                ])?;
            }
        }

        tx.commit()?;
        Ok(())
    }

    /// Loads all downloads along with their segments.
    pub fn load_all(&self) -> Result<Vec<(DownloadRecord, Vec<SegmentRecord>)>, StorageError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, kind, parent_id, url, filename, directory, category,
                    connections, total_bytes, status, validator, ranges,
                    safe_headers_json, public_only, error_code, error_message,
                    final_path, created_at, updated_at, completed_at,
                    speed_limit, file_exists_policy, queue_name
             FROM downloads ORDER BY created_at ASC;",
        )?;

        let dl_rows = stmt.query_map([], |row| {
            let kind_str: String = row.get(1)?;
            let kind = DownloadKind::from_str_opt(&kind_str).unwrap_or(DownloadKind::Plain);
            let conn_num: i64 = row.get(7)?;
            let total_opt: Option<i64> = row.get(8)?;
            let ranges_num: i64 = row.get(11)?;
            let pub_num: i64 = row.get(13)?;
            let speed_num: i64 = row.get(20).unwrap_or(0);
            let policy: Option<String> = row.get(21).ok();
            let q_name: Option<String> = row.get(22).ok();

            Ok(DownloadRecord {
                id: row.get(0)?,
                kind,
                parent_id: row.get(2)?,
                url: row.get(3)?,
                filename: row.get(4)?,
                directory: row.get(5)?,
                category: row.get(6)?,
                connections: conn_num as u32,
                total_bytes: total_opt.map(|v| v as u64),
                status: row.get(9)?,
                validator: row.get(10)?,
                ranges: ranges_num != 0,
                safe_headers_json: row.get(12)?,
                public_only: pub_num != 0,
                error_code: row.get(14)?,
                error_message: row.get(15)?,
                final_path: row.get(16)?,
                created_at: row.get(17)?,
                updated_at: row.get(18)?,
                completed_at: row.get(19)?,
                speed_limit: speed_num as u64,
                file_exists_policy: policy,
                queue_name: q_name,
            })
        })?;

        let mut results = Vec::new();
        for dl_res in dl_rows {
            let dl = dl_res?;
            let mut seg_stmt = self.conn.prepare(
                "SELECT download_id, idx, start, end, downloaded, done
                 FROM segments WHERE download_id = ?1 ORDER BY idx ASC;",
            )?;

            let seg_rows = seg_stmt.query_map(params![dl.id], |row| {
                let idx: i64 = row.get(1)?;
                let start: i64 = row.get(2)?;
                let end: i64 = row.get(3)?;
                let dl_bytes: i64 = row.get(4)?;
                let done_num: i64 = row.get(5)?;

                Ok(SegmentRecord {
                    download_id: row.get(0)?,
                    idx: idx as u32,
                    start: start as u64,
                    end: end as u64,
                    downloaded: dl_bytes as u64,
                    done: done_num != 0,
                })
            })?;

            let mut segs = Vec::new();
            for seg in seg_rows {
                segs.push(seg?);
            }

            results.push((dl, segs));
        }

        Ok(results)
    }

    /// Deletes a download record. Foreign keys cascade to segments.
    pub fn delete_download(&self, id: &str) -> Result<bool, StorageError> {
        let affected = self
            .conn
            .execute("DELETE FROM downloads WHERE id = ?1;", params![id])?;
        Ok(affected > 0)
    }

    /// Deletes all child download records of a given parent ID.
    /// True when any record names `parent_id` as its parent (e.g. a carousel's other items).
    pub fn has_children(&self, parent_id: &str) -> Result<bool, StorageError> {
        Ok(self.conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM downloads WHERE parent_id = ?1);",
            [parent_id],
            |r| r.get::<_, bool>(0),
        )?)
    }

    pub fn delete_children_of(&self, parent_id: &str) -> Result<usize, StorageError> {
        let affected = self.conn.execute(
            "DELETE FROM downloads WHERE parent_id = ?1;",
            params![parent_id],
        )?;
        Ok(affected)
    }

    /// Loads a single download record by ID.
    pub fn get_download(&self, id: &str) -> Result<Option<DownloadRecord>, StorageError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, kind, parent_id, url, filename, directory, category,
                    connections, total_bytes, status, validator, ranges,
                    safe_headers_json, public_only, error_code, error_message,
                    final_path, created_at, updated_at, completed_at,
                    speed_limit, file_exists_policy, queue_name
             FROM downloads WHERE id = ?1;",
        )?;

        let mut rows = stmt.query_map(params![id], |row| {
            let kind_str: String = row.get(1)?;
            let kind = DownloadKind::from_str_opt(&kind_str).unwrap_or(DownloadKind::Plain);
            let conn_num: i64 = row.get(7)?;
            let total_opt: Option<i64> = row.get(8)?;
            let ranges_num: i64 = row.get(11)?;
            let pub_num: i64 = row.get(13)?;
            let speed_num: i64 = row.get(20).unwrap_or(0);
            let policy: Option<String> = row.get(21).ok();
            let q_name: Option<String> = row.get(22).ok();

            Ok(DownloadRecord {
                id: row.get(0)?,
                kind,
                parent_id: row.get(2)?,
                url: row.get(3)?,
                filename: row.get(4)?,
                directory: row.get(5)?,
                category: row.get(6)?,
                connections: conn_num as u32,
                total_bytes: total_opt.map(|v| v as u64),
                status: row.get(9)?,
                validator: row.get(10)?,
                ranges: ranges_num != 0,
                safe_headers_json: row.get(12)?,
                public_only: pub_num != 0,
                error_code: row.get(14)?,
                error_message: row.get(15)?,
                final_path: row.get(16)?,
                created_at: row.get(17)?,
                updated_at: row.get(18)?,
                completed_at: row.get(19)?,
                speed_limit: speed_num as u64,
                file_exists_policy: policy,
                queue_name: q_name,
            })
        })?;

        match rows.next() {
            Some(res) => Ok(Some(res?)),
            None => Ok(None),
        }
    }

    /// Updates the category for a download.
    pub fn set_category(&self, id: &str, category: &str) -> Result<bool, StorageError> {
        let affected = self.conn.execute(
            "UPDATE downloads SET category = ?1 WHERE id = ?2;",
            params![category, id],
        )?;
        Ok(affected > 0)
    }

    /// Enforces read-only mode on the database connection for testing error handling.
    pub fn make_read_only(&self) -> Result<(), StorageError> {
        self.conn.execute_batch("PRAGMA query_only = ON;")?;
        Ok(())
    }

    /// Records a diagnostic download attempt.
    pub fn record_attempt(&self, attempt: &AttemptRecord) -> Result<(), StorageError> {
        self.conn.execute(
            "INSERT INTO attempts (download_id, at, code, message)
             VALUES (?1, ?2, ?3, ?4);",
            params![
                attempt.download_id,
                attempt.at,
                attempt.code,
                attempt.message
            ],
        )?;
        Ok(())
    }

    /// Loads diagnostic attempts for a download.
    pub fn load_attempts(&self, download_id: &str) -> Result<Vec<AttemptRecord>, StorageError> {
        let mut stmt = self.conn.prepare(
            "SELECT download_id, at, code, message FROM attempts WHERE download_id = ?1 ORDER BY at ASC;",
        )?;
        let rows = stmt.query_map(params![download_id], |row| {
            Ok(AttemptRecord {
                download_id: row.get(0)?,
                at: row.get(1)?,
                code: row.get(2)?,
                message: row.get(3)?,
            })
        })?;

        let mut results = Vec::new();
        for r in rows {
            results.push(r?);
        }
        Ok(results)
    }

    /// Gets a setting value by key.
    pub fn get_setting(&self, key: &str) -> Result<Option<String>, StorageError> {
        let mut stmt = self
            .conn
            .prepare("SELECT value FROM settings WHERE key = ?1;")?;
        let res = stmt.query_row(params![key], |row| row.get(0)).optional()?;
        Ok(res)
    }

    /// Gets a setting value by key (canonical or alias), falling back to its default if unset.
    pub fn get_setting_or_default(&self, key: &str) -> Result<String, StorageError> {
        let canon = TypedSettings::canonical_key(key)
            .ok_or_else(|| StorageError::from(rusqlite::Error::QueryReturnedNoRows))?;
        if let Some(val) = self.get_setting(canon)? {
            return Ok(val);
        }
        TypedSettings::default_for_key(canon)
            .ok_or_else(|| rusqlite::Error::QueryReturnedNoRows.into())
    }

    /// Validates and stores one typed setting under its canonical key.
    /// Returns the canonical key and the normalised value that was stored.
    pub fn set_typed_setting(
        &self,
        key: &str,
        value: &str,
    ) -> Result<Result<(&'static str, String), settings::SettingError>, StorageError> {
        match TypedSettings::validate(key, value) {
            Ok((canon, v)) => {
                self.set_setting(canon, &v)?;
                Ok(Ok((canon, v)))
            }
            Err(e) => Ok(Err(e)),
        }
    }

    /// Loads all strongly-typed settings, filling in defaults for any unset keys.
    pub fn get_typed_settings(&self) -> Result<TypedSettings, StorageError> {
        TypedSettings::from_lookup(|k| self.get_setting(k))
    }

    /// Persists all strongly-typed settings into the SQLite settings table.
    pub fn save_typed_settings(&self, settings: &TypedSettings) -> Result<(), StorageError> {
        for (k, v) in settings.to_pairs() {
            self.set_setting(k, &v)?;
        }
        Ok(())
    }

    /// Sets or updates a setting key-value pair.
    pub fn set_setting(&self, key: &str, value: &str) -> Result<(), StorageError> {
        self.conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value;",
            params![key, value],
        )?;
        Ok(())
    }

    /// Saves or updates a site login credential.
    pub fn save_site_credential(&self, cred: &SiteCredential) -> Result<(), StorageError> {
        self.conn.execute(
            "INSERT INTO site_credentials (pattern, username, password, custom_headers_json, allow_unencrypted_http, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, CURRENT_TIMESTAMP)
             ON CONFLICT(pattern) DO UPDATE SET
                 username = excluded.username,
                 password = excluded.password,
                 custom_headers_json = excluded.custom_headers_json,
                 allow_unencrypted_http = excluded.allow_unencrypted_http,
                 updated_at = CURRENT_TIMESTAMP;",
            params![
                cred.pattern,
                cred.username,
                cred.password,
                cred.custom_headers_json,
                cred.allow_unencrypted_http as i32
            ],
        )?;
        Ok(())
    }

    /// Retrieves all saved site credentials.
    pub fn list_site_credentials(&self) -> Result<Vec<SiteCredential>, StorageError> {
        let mut stmt = self.conn.prepare(
            "SELECT pattern, username, password, custom_headers_json, allow_unencrypted_http FROM site_credentials ORDER BY pattern ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(SiteCredential {
                pattern: row.get(0)?,
                username: row.get(1)?,
                password: row.get(2)?,
                custom_headers_json: row.get(3)?,
                allow_unencrypted_http: row.get::<_, i32>(4).unwrap_or(0) != 0,
            })
        })?;

        let mut results = Vec::new();
        for r in rows {
            results.push(r?);
        }
        Ok(results)
    }

    /// Finds credential for a specific hostname/domain.
    pub fn find_credential_for_host(
        &self,
        host: &str,
    ) -> Result<Option<SiteCredential>, StorageError> {
        let mut stmt = self.conn.prepare(
            "SELECT pattern, username, password, custom_headers_json, allow_unencrypted_http FROM site_credentials WHERE pattern = ?1",
        )?;
        let exact: Option<SiteCredential> = stmt
            .query_row(params![host], |row| {
                Ok(SiteCredential {
                    pattern: row.get(0)?,
                    username: row.get(1)?,
                    password: row.get(2)?,
                    custom_headers_json: row.get(3)?,
                    allow_unencrypted_http: row.get::<_, i32>(4).unwrap_or(0) != 0,
                })
            })
            .optional()?;

        if exact.is_some() {
            return Ok(exact);
        }

        // `*.example.com` covers example.com and its subdomains, never `evilexample.com`: these
        // logins answer any 401 automatically (P7-5), so a loose match leaks the password.
        let host = host.trim_end_matches('.').to_ascii_lowercase();
        let all = self.list_site_credentials()?;
        for cred in all {
            if let Some(suffix) = cred.pattern.strip_prefix("*.") {
                let suffix = suffix.trim_end_matches('.').to_ascii_lowercase();
                if !suffix.is_empty() && (host == suffix || host.ends_with(&format!(".{suffix}"))) {
                    return Ok(Some(cred));
                }
            }
        }

        Ok(None)
    }

    /// Sets (or with `format = None` clears) the conversion applied on completion (P7-7).
    pub fn set_conversion(
        &self,
        job_id: &str,
        format: Option<(&str, u32, Option<&str>)>,
    ) -> Result<(), StorageError> {
        match format {
            Some((f, kbps, title)) => self.conn.execute(
                "INSERT INTO post_conversions (job_id, format, kbps, title) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(job_id) DO UPDATE SET format = excluded.format, kbps = excluded.kbps,
                 title = excluded.title;",
                rusqlite::params![job_id, f, kbps as i64, title],
            )?,
            None => self.conn.execute(
                "DELETE FROM post_conversions WHERE job_id = ?1;",
                rusqlite::params![job_id],
            )?,
        };
        Ok(())
    }

    /// Every pending conversion.
    pub fn conversions(&self) -> Result<Vec<PendingConversion>, StorageError> {
        let mut stmt = self
            .conn
            .prepare("SELECT job_id, format, kbps, title FROM post_conversions;")?;
        let rows = stmt.query_map([], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get::<_, i64>(2)? as u32, r.get(3)?))
        })?;
        Ok(rows.filter_map(Result::ok).collect())
    }

    /// Remembers the page a resolver job was created from (P7-6) and the yt-dlp format the user
    /// chose (None = best), so a restart or a re-resolve (P7-9) asks for the same quality.
    pub fn set_resolved_source(
        &self,
        job_id: &str,
        page_url: &str,
        format: Option<&str>,
    ) -> Result<(), StorageError> {
        self.conn.execute(
            "INSERT INTO resolved_sources (job_id, page_url, format) VALUES (?1, ?2, ?3)
             ON CONFLICT(job_id) DO UPDATE SET page_url = excluded.page_url,
                                               format = excluded.format;",
            rusqlite::params![job_id, page_url, format],
        )?;
        Ok(())
    }

    /// The yt-dlp format stored with a resolver job; None = best quality (or not a resolver job).
    pub fn resolved_format(&self, job_id: &str) -> Result<Option<String>, StorageError> {
        Ok(self
            .conn
            .query_row(
                "SELECT format FROM resolved_sources WHERE job_id = ?1;",
                rusqlite::params![job_id],
                |r| r.get::<_, Option<String>>(0),
            )
            .optional()?
            .flatten())
    }

    pub fn resolved_source(&self, job_id: &str) -> Result<Option<String>, StorageError> {
        Ok(self
            .conn
            .query_row(
                "SELECT page_url FROM resolved_sources WHERE job_id = ?1;",
                rusqlite::params![job_id],
                |r| r.get(0),
            )
            .optional()?)
    }

    /// Empties the stored password of a credential once it is in the OS keyring (P7-5).
    pub fn clear_site_password(&self, pattern: &str) -> Result<(), StorageError> {
        self.conn.execute(
            "UPDATE site_credentials SET password = '' WHERE pattern = ?1;",
            rusqlite::params![pattern],
        )?;
        // Leave no copy of the old value in the WAL or in free pages (`secure_delete` is on).
        self.conn
            .query_row("PRAGMA wal_checkpoint(TRUNCATE);", [], |_| Ok(()))?;
        Ok(())
    }

    /// Deletes a credential entry by domain pattern.
    pub fn delete_site_credential(&self, pattern: &str) -> Result<bool, StorageError> {
        let affected = self.conn.execute(
            "DELETE FROM site_credentials WHERE pattern = ?1",
            params![pattern],
        )?;
        Ok(affected > 0)
    }

    /// Saves or updates a named queue configuration.
    pub fn save_queue(&self, q: &QueueRecord) -> Result<(), StorageError> {
        self.conn.execute(
            "INSERT INTO queues (
                name, schedule_type, start_time_secs, stop_time_secs,
                days_mask, max_simultaneous, retry_count, power_action,
                is_sync, sync_interval_secs, is_running
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
            ON CONFLICT(name) DO UPDATE SET
                schedule_type = excluded.schedule_type,
                start_time_secs = excluded.start_time_secs,
                stop_time_secs = excluded.stop_time_secs,
                days_mask = excluded.days_mask,
                max_simultaneous = excluded.max_simultaneous,
                retry_count = excluded.retry_count,
                power_action = excluded.power_action,
                is_sync = excluded.is_sync,
                sync_interval_secs = excluded.sync_interval_secs,
                is_running = excluded.is_running;",
            params![
                q.name,
                q.schedule_type,
                q.start_time_secs.map(|s| s as i64),
                q.stop_time_secs.map(|s| s as i64),
                q.days_mask as i64,
                q.max_simultaneous as i64,
                q.retry_count as i64,
                q.power_action,
                if q.is_sync { 1i64 } else { 0i64 },
                q.sync_interval_secs as i64,
                if q.is_running { 1i64 } else { 0i64 },
            ],
        )?;
        Ok(())
    }

    /// Loads all named queues.
    pub fn load_queues(&self) -> Result<Vec<QueueRecord>, StorageError> {
        let mut stmt = self.conn.prepare(
            "SELECT name, schedule_type, start_time_secs, stop_time_secs,
                    days_mask, max_simultaneous, retry_count, power_action,
                    is_sync, sync_interval_secs, is_running
             FROM queues ORDER BY name ASC;",
        )?;
        let rows = stmt.query_map([], |row| {
            let start_opt: Option<i64> = row.get(2)?;
            let stop_opt: Option<i64> = row.get(3)?;
            let mask: i64 = row.get(4)?;
            let max_s: i64 = row.get(5)?;
            let retry: i64 = row.get(6)?;
            let is_sync_i: i64 = row.get(8)?;
            let sync_int: i64 = row.get(9)?;
            let is_run_i: i64 = row.get(10)?;
            Ok(QueueRecord {
                name: row.get(0)?,
                schedule_type: row.get(1)?,
                start_time_secs: start_opt.map(|s| s as u64),
                stop_time_secs: stop_opt.map(|s| s as u32),
                days_mask: mask as u32,
                max_simultaneous: max_s as u32,
                retry_count: retry as u32,
                power_action: row.get(7)?,
                is_sync: is_sync_i != 0,
                sync_interval_secs: sync_int as u32,
                is_running: is_run_i != 0,
            })
        })?;
        let mut list = Vec::new();
        for r in rows {
            list.push(r?);
        }
        Ok(list)
    }

    /// Deletes a named queue.
    pub fn delete_queue(&self, name: &str) -> Result<bool, StorageError> {
        let affected = self
            .conn
            .execute("DELETE FROM queues WHERE name = ?1;", params![name])?;
        Ok(affected > 0)
    }

    /// Saves ordered job IDs assigned to a queue.
    pub fn save_queue_items(&self, queue_name: &str, items: &[String]) -> Result<(), StorageError> {
        self.conn.execute(
            "DELETE FROM queue_items WHERE queue_name = ?1;",
            params![queue_name],
        )?;
        for (pos, id) in items.iter().enumerate() {
            self.conn.execute(
                "INSERT INTO queue_items (queue_name, job_id, position) VALUES (?1, ?2, ?3);",
                params![queue_name, id, pos as i64],
            )?;
        }
        Ok(())
    }

    /// Loads job IDs assigned to a queue ordered by position.
    pub fn load_queue_items(&self, queue_name: &str) -> Result<Vec<String>, StorageError> {
        let mut stmt = self.conn.prepare(
            "SELECT job_id FROM queue_items WHERE queue_name = ?1 ORDER BY position ASC;",
        )?;
        let rows = stmt.query_map(params![queue_name], |row| row.get(0))?;
        let mut list = Vec::new();
        for r in rows {
            list.push(r?);
        }
        Ok(list)
    }

    /// Updates per-job overrides (speed limit, file-exists policy, queue name).
    pub fn set_job_overrides(
        &self,
        job_id: &str,
        speed_limit: Option<u64>,
        policy: Option<&str>,
        queue_name: Option<&str>,
    ) -> Result<bool, StorageError> {
        let (set_q, q_val) = match queue_name {
            Some("") => (true, None),
            Some(q) => (true, Some(q)),
            None => (false, None),
        };
        let affected = if set_q {
            self.conn.execute(
                "UPDATE downloads SET
                    speed_limit = COALESCE(?1, speed_limit),
                    file_exists_policy = COALESCE(?2, file_exists_policy),
                    queue_name = ?3
                 WHERE id = ?4;",
                params![speed_limit.map(|s| s as i64), policy, q_val, job_id],
            )?
        } else {
            self.conn.execute(
                "UPDATE downloads SET
                    speed_limit = COALESCE(?1, speed_limit),
                    file_exists_policy = COALESCE(?2, file_exists_policy)
                 WHERE id = ?3;",
                params![speed_limit.map(|s| s as i64), policy, job_id],
            )?
        };
        Ok(affected > 0)
    }
}

fn run_migrations(conn: &Connection) -> Result<(), StorageError> {
    let user_version: i64 = conn.query_row("PRAGMA user_version;", [], |r| r.get(0))?;
    if user_version == 0 {
        let table_exists: bool = conn
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE type='table' AND name='downloads';",
                [],
                |r| r.get::<_, i64>(0),
            )
            .map(|c| c > 0)?;

        if table_exists {
            let row_count: i64 = conn
                .query_row("SELECT count(*) FROM downloads;", [], |r| r.get(0))
                .unwrap_or(0);
            if row_count == 0 {
                conn.execute("DROP TABLE downloads;", [])?;
            } else {
                conn.execute("ALTER TABLE downloads RENAME TO downloads_legacy;", [])?;
            }
        }

        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS downloads (
                id TEXT PRIMARY KEY,
                kind TEXT CHECK(kind IN ('plain','adaptive','sabr','hls','dash','ftp')),
                parent_id TEXT NULL,
                url TEXT NOT NULL,
                filename TEXT NOT NULL,
                directory TEXT NOT NULL,
                category TEXT NOT NULL,
                connections INT NOT NULL,
                total_bytes INT NULL,
                status TEXT NOT NULL,
                validator TEXT NULL,
                ranges INT NOT NULL DEFAULT 1,
                safe_headers_json TEXT NOT NULL DEFAULT '{}',
                public_only INT NOT NULL DEFAULT 0,
                error_code TEXT NULL,
                error_message TEXT NULL,
                final_path TEXT NULL,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL,
                completed_at TEXT NULL,
                speed_limit INT NOT NULL DEFAULT 0,
                file_exists_policy TEXT NULL,
                queue_name TEXT NULL
            );

            CREATE TABLE IF NOT EXISTS segments (
                download_id TEXT NOT NULL REFERENCES downloads(id) ON DELETE CASCADE,
                idx INT NOT NULL,
                start INT NOT NULL,
                end INT NOT NULL,
                downloaded INT NOT NULL DEFAULT 0,
                done INT NOT NULL DEFAULT 0,
                PRIMARY KEY(download_id, idx)
            );

            CREATE TABLE IF NOT EXISTS attempts (
                download_id TEXT NOT NULL,
                at TEXT NOT NULL,
                code TEXT NOT NULL,
                message TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS settings (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS site_credentials (
                pattern TEXT PRIMARY KEY,
                username TEXT NOT NULL,
                password TEXT NOT NULL,
                custom_headers_json TEXT,
                allow_unencrypted_http INT NOT NULL DEFAULT 0,
                updated_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP
            );

            CREATE TABLE IF NOT EXISTS queues (
                name TEXT PRIMARY KEY,
                schedule_type INT NOT NULL DEFAULT 0,
                start_time_secs INT,
                stop_time_secs INT,
                days_mask INT NOT NULL DEFAULT 127,
                max_simultaneous INT NOT NULL DEFAULT 1,
                retry_count INT NOT NULL DEFAULT 0,
                power_action INT NOT NULL DEFAULT 0,
                is_sync INT NOT NULL DEFAULT 0,
                sync_interval_secs INT NOT NULL DEFAULT 300,
                is_running INT NOT NULL DEFAULT 0,
                created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP
            );

            CREATE TABLE IF NOT EXISTS queue_items (
                queue_name TEXT NOT NULL REFERENCES queues(name) ON DELETE CASCADE,
                job_id TEXT NOT NULL REFERENCES downloads(id) ON DELETE CASCADE,
                position INT NOT NULL,
                PRIMARY KEY(queue_name, job_id)
            );

            CREATE INDEX IF NOT EXISTS idx_queue_items_pos ON queue_items(queue_name, position);

            PRAGMA user_version = 3;",
        )?;
    } else {
        if user_version < 2 {
            conn.execute_batch(
                "ALTER TABLE downloads ADD COLUMN speed_limit INT NOT NULL DEFAULT 0;
                 ALTER TABLE downloads ADD COLUMN file_exists_policy TEXT NULL;
                 ALTER TABLE downloads ADD COLUMN queue_name TEXT NULL;

                 CREATE TABLE IF NOT EXISTS queues (
                     name TEXT PRIMARY KEY,
                     schedule_type INT NOT NULL DEFAULT 0,
                     start_time_secs INT,
                     stop_time_secs INT,
                     days_mask INT NOT NULL DEFAULT 127,
                     max_simultaneous INT NOT NULL DEFAULT 1,
                     retry_count INT NOT NULL DEFAULT 0,
                     power_action INT NOT NULL DEFAULT 0,
                     is_sync INT NOT NULL DEFAULT 0,
                     sync_interval_secs INT NOT NULL DEFAULT 300,
                     is_running INT NOT NULL DEFAULT 0,
                     created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP
                 );

                 CREATE TABLE IF NOT EXISTS queue_items (
                     queue_name TEXT NOT NULL REFERENCES queues(name) ON DELETE CASCADE,
                     job_id TEXT NOT NULL REFERENCES downloads(id) ON DELETE CASCADE,
                     position INT NOT NULL,
                     PRIMARY KEY(queue_name, job_id)
                 );

                 CREATE INDEX IF NOT EXISTS idx_queue_items_pos ON queue_items(queue_name, position);",
            )?;
        }
        if user_version < 3 {
            // Rebuild `downloads` with the wider kind CHECK ('hls','dash','ftp'). SQLite cannot
            // alter a CHECK, so the table is copied. All of it runs in one transaction: an
            // interrupted upgrade leaves the v2 table untouched instead of losing it between DROP
            // and RENAME. `foreign_keys` cannot change inside a transaction, hence outside.
            conn.execute_batch("PRAGMA foreign_keys = OFF;")?;
            let rebuilt = conn.execute_batch(
                "BEGIN IMMEDIATE;
                 DROP TABLE IF EXISTS downloads_new;
                 CREATE TABLE downloads_new (
                     id TEXT PRIMARY KEY,
                     kind TEXT CHECK(kind IN ('plain','adaptive','sabr','hls','dash','ftp')),
                     parent_id TEXT NULL,
                     url TEXT NOT NULL,
                     filename TEXT NOT NULL,
                     directory TEXT NOT NULL,
                     category TEXT NOT NULL,
                     connections INT NOT NULL,
                     total_bytes INT NULL,
                     status TEXT NOT NULL,
                     validator TEXT NULL,
                     ranges INT NOT NULL DEFAULT 1,
                     safe_headers_json TEXT NOT NULL DEFAULT '{}',
                     public_only INT NOT NULL DEFAULT 0,
                     error_code TEXT NULL,
                     error_message TEXT NULL,
                     final_path TEXT NULL,
                     created_at TEXT NOT NULL,
                     updated_at TEXT NOT NULL,
                     completed_at TEXT NULL,
                     speed_limit INT NOT NULL DEFAULT 0,
                     file_exists_policy TEXT NULL,
                     queue_name TEXT NULL
                 );

                 INSERT INTO downloads_new (
                     id, kind, parent_id, url, filename, directory, category,
                     connections, total_bytes, status, validator, ranges,
                     safe_headers_json, public_only, error_code, error_message,
                     final_path, created_at, updated_at, completed_at,
                     speed_limit, file_exists_policy, queue_name
                 ) SELECT
                     id, kind, parent_id, url, filename, directory, category,
                     connections, total_bytes, status, validator, ranges,
                     safe_headers_json, public_only, error_code, error_message,
                     final_path, created_at, updated_at, completed_at,
                     speed_limit, file_exists_policy, queue_name
                 FROM downloads;

                 DROP TABLE downloads;
                 ALTER TABLE downloads_new RENAME TO downloads;
                 PRAGMA user_version = 3;
                 COMMIT;",
            );
            if rebuilt.is_err() {
                let _ = conn.execute_batch("ROLLBACK;");
            }
            conn.execute_batch("PRAGMA foreign_keys = ON;")?;
            rebuilt?;
        }
    }

    // P7-7: conversion to apply when a download completes (MP3/M4A, remux, SRT).
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS post_conversions (
             job_id TEXT PRIMARY KEY REFERENCES downloads(id) ON DELETE CASCADE,
             format TEXT NOT NULL,
             kbps INT NOT NULL DEFAULT 0,
             title TEXT NULL
         );",
    )?;
    // P7-6: the page a resolver (yt-dlp) job came from, so an expired media URL can be resolved
    // again (P7-9). Deleted with its download.
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS resolved_sources (
             job_id TEXT PRIMARY KEY REFERENCES downloads(id) ON DELETE CASCADE,
             page_url TEXT NOT NULL
         );",
    )?;
    // Phase 12 review (F-D): the yt-dlp format chosen for a resolver job; NULL = best.
    let has_resolved_format: bool = conn
        .query_row(
            "SELECT count(*) FROM pragma_table_info('resolved_sources') WHERE name='format';",
            [],
            |r| r.get::<_, i64>(0),
        )
        .map(|c| c > 0)
        .unwrap_or(false);
    if !has_resolved_format {
        conn.execute(
            "ALTER TABLE resolved_sources ADD COLUMN format TEXT NULL;",
            [],
        )?;
    }

    // P9-0: allow unencrypted HTTP for Basic auth on site credentials
    let has_allow_unenc: bool = conn
        .query_row(
            "SELECT count(*) FROM pragma_table_info('site_credentials') WHERE name='allow_unencrypted_http';",
            [],
            |r| r.get::<_, i64>(0),
        )
        .map(|c| c > 0)
        .unwrap_or(false);
    if !has_allow_unenc {
        let _ = conn.execute(
            "ALTER TABLE site_credentials ADD COLUMN allow_unencrypted_http INT NOT NULL DEFAULT 0;",
            [],
        );
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_site_credential_crud_and_matching() {
        let storage = Storage::open(":memory:").expect("Open in-memory db");

        let c1 = SiteCredential {
            pattern: "rapidgator.net".to_string(),
            username: "john_doe".to_string(),
            password: "secret_password".to_string(),
            custom_headers_json: Some(r#"{"Cookie":"session=xyz"}"#.to_string()),
            allow_unencrypted_http: false,
        };
        let c2 = SiteCredential {
            pattern: "*.corp.internal".to_string(),
            username: "admin".to_string(),
            password: "super_token".to_string(),
            custom_headers_json: None,
            allow_unencrypted_http: true,
        };

        storage.save_site_credential(&c1).unwrap();
        storage.save_site_credential(&c2).unwrap();

        let list = storage.list_site_credentials().unwrap();
        assert_eq!(list.len(), 2);

        let found1 = storage.find_credential_for_host("rapidgator.net").unwrap();
        assert!(found1.is_some());
        assert_eq!(found1.unwrap().username, "john_doe");

        let found2 = storage
            .find_credential_for_host("files.corp.internal")
            .unwrap();
        assert!(found2.is_some());
        assert_eq!(found2.unwrap().username, "admin");

        let none = storage.find_credential_for_host("google.com").unwrap();
        assert!(none.is_none());
        // Phase 7 review: a wildcard is a domain boundary, case-insensitive.
        assert!(storage
            .find_credential_for_host("evilcorp.internal")
            .unwrap()
            .is_none());
        assert!(storage
            .find_credential_for_host("xcorp.internal")
            .unwrap()
            .is_none());
        assert!(storage
            .find_credential_for_host("Files.CORP.internal.")
            .unwrap()
            .is_some());
        assert!(storage
            .find_credential_for_host("corp.internal")
            .unwrap()
            .is_some());

        assert!(storage.delete_site_credential("rapidgator.net").unwrap());
        assert_eq!(storage.list_site_credentials().unwrap().len(), 1);
    }
}
