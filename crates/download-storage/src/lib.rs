//! DownloadForge Storage: SQLite ACID persistence with WAL mode and crash recovery.
//!
//! Mental Model for MERN developers:
//! This is like your Mongoose Model / MongoDB Collection layer (`models/SiteCredential.js` & `models/Download.js`).
//! In native desktop development, we use SQLite in WAL (Write-Ahead Logging) mode which gives:
//! 1. Zero server setup (unlike MongoDB which runs as a daemon service).
//! 2. ACID transactions (if power cuts off, atomic commits never corrupt partial records).
//! 3. Ultra-fast local reads/writes directly in-process.

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::path::Path;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum StorageError {
    #[error("SQLite error: {0}")]
    Sqlite(#[from] rusqlite::Error),
}

/// Site Login / Credential entry stored in SQLite.
/// IDM allows storing user credentials per pattern/domain.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SiteCredential {
    pub pattern: String, // e.g. "members.example.com", "*.protected.org", or "192.168.1.100"
    pub username: String,
    pub password: String,
    pub custom_headers_json: Option<String>, // optional custom Cookie or User-Agent headers
}

pub struct Storage {
    conn: Connection,
}

impl Storage {
    pub fn open<P: AsRef<Path>>(path: P) -> Result<Self, StorageError> {
        let conn = Connection::open(path)?;
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA foreign_keys = ON;
             CREATE TABLE IF NOT EXISTS downloads (
                 id TEXT PRIMARY KEY,
                 url TEXT NOT NULL,
                 filename TEXT NOT NULL,
                 directory TEXT NOT NULL,
                 category TEXT NOT NULL,
                 total_bytes INTEGER,
                 downloaded_bytes INTEGER DEFAULT 0,
                 status TEXT NOT NULL,
                 validator TEXT,
                 resumable INTEGER DEFAULT 1,
                 created_at TEXT NOT NULL,
                 completed_at TEXT
             );
             CREATE TABLE IF NOT EXISTS site_credentials (
                 pattern TEXT PRIMARY KEY,
                 username TEXT NOT NULL,
                 password TEXT NOT NULL,
                 custom_headers_json TEXT,
                 updated_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP
             );",
        )?;
        Ok(Self { conn })
    }

    pub fn connection(&self) -> &Connection {
        &self.conn
    }

    /// Saves or updates a site login credential.
    /// Equivalent to Mongoose: `SiteCredential.findOneAndUpdate({ pattern }, update, { upsert: true })`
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
    /// Equivalent to Mongoose: `SiteCredential.find({}).sort({ pattern: 1 })`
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
    /// Supports exact domain match and wildcard prefix (e.g. *.domain.com).
    pub fn find_credential_for_host(
        &self,
        host: &str,
    ) -> Result<Option<SiteCredential>, StorageError> {
        // First try exact match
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

        // If not found, check wildcards: e.g. host is "sub.example.com", match "*.example.com"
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
    /// Equivalent to Mongoose: `SiteCredential.deleteOne({ pattern })`
    pub fn delete_site_credential(&self, pattern: &str) -> Result<bool, StorageError> {
        let affected = self.conn.execute(
            "DELETE FROM site_credentials WHERE pattern = ?1",
            params![pattern],
        )?;
        Ok(affected > 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_site_credential_crud_and_matching() {
        let storage = Storage::open(":memory:").expect("Open in-memory db");

        // 1. Add credentials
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

        // 2. List credentials
        let list = storage.list_site_credentials().unwrap();
        assert_eq!(list.len(), 2);

        // 3. Exact match
        let found1 = storage.find_credential_for_host("rapidgator.net").unwrap();
        assert!(found1.is_some());
        assert_eq!(found1.unwrap().username, "john_doe");

        // 4. Wildcard match
        let found2 = storage
            .find_credential_for_host("files.corp.internal")
            .unwrap();
        assert!(found2.is_some());
        assert_eq!(found2.unwrap().username, "admin");

        // 5. Non-match
        let none = storage.find_credential_for_host("google.com").unwrap();
        assert!(none.is_none());

        // 6. Delete
        assert!(storage.delete_site_credential("rapidgator.net").unwrap());
        assert_eq!(storage.list_site_credentials().unwrap().len(), 1);
    }
}
