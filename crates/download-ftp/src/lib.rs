//! `download-ftp`: FTP and FTPS downloads for DownloadForge (P7-3).
//!
//! An in-house Tokio client ([`client`]) and a segmented, resumable downloader
//! ([`downloader`]): several `REST` + `RETR` connections write straight into one part file in
//! the engine's parts directory, and the per-segment progress is saved so a pause or a restart
//! continues where it stopped.

pub mod client;
pub mod downloader;
pub mod socks;

pub use client::{ClientOptions, Security, Target};
pub use downloader::{adjust_concurrency_on_421, FtpDownloader, FtpJob};
pub use socks::Socks5;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum FtpError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("TLS error: {0}")]
    Tls(std::io::Error),
    #[error("URL error: {0}")]
    Url(#[from] url::ParseError),
    #[error("Blocked by network policy: {0}")]
    PolicyBlocked(String),
    #[error("The server rejected the user name or password")]
    AuthFailed,
    #[error("Server connection limit exceeded (421): {0}")]
    TooManyConnections(String),
    #[error("File not found on the server: {0}")]
    NotFound(String),
    #[error("FTP protocol error: {0}")]
    Protocol(String),
    #[error("A file with this name already exists: {0}")]
    AlreadyExists(String),
    #[error("Cancelled")]
    Cancelled,
}

impl FtpError {
    /// Errors worth retrying on a new connection.
    pub fn is_transient(&self) -> bool {
        matches!(
            self,
            FtpError::Io(_) | FtpError::Protocol(_) | FtpError::TooManyConnections(_)
        )
    }

    /// Engine error code (catalogue key) for the desktop.
    pub fn code(&self) -> &'static str {
        match self {
            FtpError::PolicyBlocked(_) => "POLICY_BLOCKED",
            FtpError::AuthFailed => "ACCESS_DENIED",
            FtpError::TooManyConnections(_) => "SERVER_LIMIT",
            FtpError::NotFound(_) => "REMOTE_NOT_FOUND",
            FtpError::AlreadyExists(_) => "FILE_ALREADY_EXISTS",
            FtpError::Io(_) | FtpError::Tls(_) => "NETWORK",
            FtpError::Cancelled => "CANCELLED",
            FtpError::Url(_) => "URL_INVALID",
            FtpError::Protocol(_) => "FTP_FAILED",
        }
    }
}
