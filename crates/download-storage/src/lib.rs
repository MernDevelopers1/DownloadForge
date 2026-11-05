//! DownloadForge Storage: SQLite ACID persistence with WAL mode and crash recovery.

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::path::Path;
use thiserror::Error;

pub mod settings;
pub use settings::TypedSettings;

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
}

impl DownloadKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            DownloadKind::Plain => "plain",
            DownloadKind::Adaptive => "adaptive",
            DownloadKind::Sabr => "sabr",
        }
    }

    pub fn from_str_opt(s: &str) -> Option<Self> {
        match s {
            "plain" => Some(DownloadKind::Plain),
            "adaptive" => Some(DownloadKind::Adaptive),
            "sabr" => Some(DownloadKind::Sabr),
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
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SiteCredential {
    pub pattern: String,
    pub username: String,
    pub password: String,
    pub custom_headers_json: Option<String>,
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
             PRAGMA foreign_keys = ON;",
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
        self.conn.execute(
            "INSERT INTO downloads (
                id, kind, parent_id, url, filename, directory, category,
                connections, total_bytes, status, validator, ranges,
                safe_headers_json, public_only, error_code, error_message,
                final_path, created_at, updated_at, completed_at
            ) VALUES (
                ?1, ?2, ?3, ?4, ?5, ?6, ?7,
                ?8, ?9, ?10, ?11, ?12,
                ?13, ?14, ?15, ?16,
                ?17, ?18, ?19, ?20
            ) ON CONFLICT(id) DO UPDATE SET
                kind = excluded.kind,
                parent_id = excluded.parent_id,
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
                    final_path, created_at, updated_at, completed_at
             FROM downloads ORDER BY created_at ASC;",
        )?;

        let dl_rows = stmt.query_map([], |row| {
            let kind_str: String = row.get(1)?;
            let kind = DownloadKind::from_str_opt(&kind_str).unwrap_or(DownloadKind::Plain);
            let conn_num: i64 = row.get(7)?;
            let total_opt: Option<i64> = row.get(8)?;
            let ranges_num: i64 = row.get(11)?;
            let pub_num: i64 = row.get(13)?;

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
                    final_path, created_at, updated_at, completed_at
             FROM downloads WHERE id = ?1;",
        )?;

        let mut rows = stmt.query_map(params![id], |row| {
            let kind_str: String = row.get(1)?;
            let kind = DownloadKind::from_str_opt(&kind_str).unwrap_or(DownloadKind::Plain);
            let conn_num: i64 = row.get(7)?;
            let total_opt: Option<i64> = row.get(8)?;
            let ranges_num: i64 = row.get(11)?;
            let pub_num: i64 = row.get(13)?;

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

    /// Gets a setting value by key, falling back to standard default if unset.
    pub fn get_setting_or_default(&self, key: &str) -> Result<String, StorageError> {
        if let Some(val) = self.get_setting(key)? {
            return Ok(val);
        }
        TypedSettings::default_for_key(key)
            .ok_or_else(|| rusqlite::Error::QueryReturnedNoRows.into())
    }

    /// Loads all strongly-typed settings, filling in defaults for any unset keys.
    pub fn get_typed_settings(&self) -> Result<TypedSettings, StorageError> {
        let def = TypedSettings::default();
        let max_conn_dl = self
            .get_setting("connection.max_connections_per_download")?
            .and_then(|s| s.parse::<u32>().ok())
            .unwrap_or(def.max_connections_per_download);
        let max_conn_srv = self
            .get_setting("connection.max_connections_per_server")?
            .and_then(|s| s.parse::<u32>().ok())
            .unwrap_or(def.max_connections_per_server);
        let speed_limit = self
            .get_setting("connection.global_speed_limit_kbps")?
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(def.global_speed_limit_kbps);
        let duplicate_policy = self
            .get_setting("downloads.duplicate_policy")?
            .unwrap_or(def.file_exists_policy);
        let default_dir = self
            .get_setting("downloads.default_directory")?
            .unwrap_or(def.default_download_directory);
        let temp_dir = self
            .get_setting("downloads.temporary_directory")?
            .unwrap_or(def.temporary_directory);
        let clip = self
            .get_setting("general.monitor_clipboard")?
            .and_then(|s| s.parse::<bool>().ok())
            .unwrap_or(def.monitor_clipboard);
        let file_info = self
            .get_setting("general.show_file_info_dialog")?
            .and_then(|s| s.parse::<bool>().ok())
            .unwrap_or(def.show_file_info_dialog);
        let login = self
            .get_setting("general.start_on_login")?
            .and_then(|s| s.parse::<bool>().ok())
            .unwrap_or(def.start_on_login);
        let av_enabled = self
            .get_setting("antivirus.enabled")?
            .and_then(|s| s.parse::<bool>().ok())
            .unwrap_or(def.antivirus_enabled);
        let av_cmd = self
            .get_setting("antivirus.command")?
            .unwrap_or(def.antivirus_command);
        let av_args = self
            .get_setting("antivirus.args")?
            .unwrap_or(def.antivirus_args);

        Ok(TypedSettings {
            max_connections_per_download: max_conn_dl,
            max_connections_per_server: max_conn_srv,
            global_speed_limit_kbps: speed_limit,
            file_exists_policy: duplicate_policy,
            default_download_directory: default_dir,
            temporary_directory: temp_dir,
            monitor_clipboard: clip,
            show_file_info_dialog: file_info,
            start_on_login: login,
            antivirus_enabled: av_enabled,
            antivirus_command: av_cmd,
            antivirus_args: av_args,
        })
    }

    /// Persists all strongly-typed settings into the SQLite settings table.
    pub fn save_typed_settings(&self, settings: &TypedSettings) -> Result<(), StorageError> {
        self.set_setting(
            "connection.max_connections_per_download",
            &settings.max_connections_per_download.to_string(),
        )?;
        self.set_setting(
            "connection.max_connections_per_server",
            &settings.max_connections_per_server.to_string(),
        )?;
        self.set_setting(
            "connection.global_speed_limit_kbps",
            &settings.global_speed_limit_kbps.to_string(),
        )?;
        self.set_setting("downloads.duplicate_policy", &settings.file_exists_policy)?;
        self.set_setting(
            "downloads.default_directory",
            &settings.default_download_directory,
        )?;
        self.set_setting(
            "downloads.temporary_directory",
            &settings.temporary_directory,
        )?;
        self.set_setting(
            "general.monitor_clipboard",
            &settings.monitor_clipboard.to_string(),
        )?;
        self.set_setting(
            "general.show_file_info_dialog",
            &settings.show_file_info_dialog.to_string(),
        )?;
        self.set_setting(
            "general.start_on_login",
            &settings.start_on_login.to_string(),
        )?;
        self.set_setting("antivirus.enabled", &settings.antivirus_enabled.to_string())?;
        self.set_setting("antivirus.command", &settings.antivirus_command)?;
        self.set_setting("antivirus.args", &settings.antivirus_args)?;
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
            "INSERT INTO site_credentials (pattern, username, password, custom_headers_json, updated_at)
             VALUES (?1, ?2, ?3, ?4, CURRENT_TIMESTAMP)
             ON CONFLICT(pattern) DO UPDATE SET
                 username = excluded.username,
                 password = excluded.password,
                 custom_headers_json = excluded.custom_headers_json,
                 updated_at = CURRENT_TIMESTAMP;",
            params![
                cred.pattern,
                cred.username,
                cred.password,
                cred.custom_headers_json
            ],
        )?;
        Ok(())
    }

    /// Retrieves all saved site credentials.
    pub fn list_site_credentials(&self) -> Result<Vec<SiteCredential>, StorageError> {
        let mut stmt = self.conn.prepare(
            "SELECT pattern, username, password, custom_headers_json FROM site_credentials ORDER BY pattern ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(SiteCredential {
                pattern: row.get(0)?,
                username: row.get(1)?,
                password: row.get(2)?,
                custom_headers_json: row.get(3)?,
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
            "SELECT pattern, username, password, custom_headers_json FROM site_credentials WHERE pattern = ?1",
        )?;
        let exact: Option<SiteCredential> = stmt
            .query_row(params![host], |row| {
                Ok(SiteCredential {
                    pattern: row.get(0)?,
                    username: row.get(1)?,
                    password: row.get(2)?,
                    custom_headers_json: row.get(3)?,
                })
            })
            .optional()?;

        if exact.is_some() {
            return Ok(exact);
        }

        let all = self.list_site_credentials()?;
        for cred in all {
            if cred.pattern.starts_with("*.") {
                let suffix = &cred.pattern[2..];
                if host.ends_with(suffix) {
                    return Ok(Some(cred));
                }
            }
        }

        Ok(None)
    }

    /// Deletes a credential entry by domain pattern.
    pub fn delete_site_credential(&self, pattern: &str) -> Result<bool, StorageError> {
        let affected = self.conn.execute(
            "DELETE FROM site_credentials WHERE pattern = ?1",
            params![pattern],
        )?;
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
                kind TEXT CHECK(kind IN ('plain','adaptive','sabr')),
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
                completed_at TEXT NULL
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
                updated_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP
            );

            PRAGMA user_version = 1;",
        )?;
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
        };
        let c2 = SiteCredential {
            pattern: "*.corp.internal".to_string(),
            username: "admin".to_string(),
            password: "super_token".to_string(),
            custom_headers_json: None,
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

        assert!(storage.delete_site_credential("rapidgator.net").unwrap());
        assert_eq!(storage.list_site_credentials().unwrap().len(), 1);
    }
}
