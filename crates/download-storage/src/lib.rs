//! DownloadForge Storage: SQLite ACID persistence with WAL mode and crash recovery.

use rusqlite::Connection;
use std::path::Path;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum StorageError {
    #[error("SQLite error: {0}")]
    Sqlite(#[from] rusqlite::Error),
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
             );",
        )?;
        Ok(Self { conn })
    }

    pub fn connection(&self) -> &Connection {
        &self.conn
    }
}
