//! `download-api`: Unified command, event, error-code, and model definitions
//! shared between bridge, desktop, and core engine.
//!
//! Pure serde types with zero I/O dependencies for rapid compilation and ABI stability.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// API protocol version constant. Incremented when wire protocol or schema contracts evolve.
pub const API_VERSION: u32 = 1;

/// Central source of truth for DownloadForge error codes.
///
/// The engine emits fine-grained wire codes (`NET_TIMEOUT`, `HTTP_404`, `IO_DISK_FULL`, ...);
/// [`ErrorCode::from_code_str`] maps every one of them to a variant, and
/// [`ErrorCode::user_facing_message`] is the only place user-visible error text lives.
/// The FFI's `df_error_catalog_message` serves these strings; it must not keep its own copy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorCode {
    UrlInvalid,
    PathInvalid,
    Network,
    HttpNotOk,
    RangeNotSupported,
    Integrity,
    Io,
    Database,
    NotFound,
    AlreadyRunning,
    Cancelled,
    MuxFailed,
    SessionExpired,
    ProbeFailed,
    Internal,
    // Added at the Phase 2 review so every code the engine emits has a specific message.
    NetworkTimeout,
    AccessDenied,
    RemoteNotFound,
    RateLimited,
    ServerError,
    RemoteChanged,
    ContentEncoding,
    DiskFull,
    PermissionDenied,
    PolicyBlocked,
    SabrFailed,
    HlsFailed,
    DashFailed,
    FtpFailed,
    YtdlpMissing,
    ResolveFailed,
    ConvertFailed,
    TorrentFailed,
    TorrentUnsupported,
    InvalidState,
    FileAlreadyExists,
    RefreshMismatch,
    ChecksumMismatch,
    Skipped,
}

impl ErrorCode {
    /// Every variant, for exhaustive tests and catalogue tables.
    pub const ALL: [ErrorCode; 39] = [
        ErrorCode::UrlInvalid,
        ErrorCode::PathInvalid,
        ErrorCode::Network,
        ErrorCode::HttpNotOk,
        ErrorCode::RangeNotSupported,
        ErrorCode::Integrity,
        ErrorCode::Io,
        ErrorCode::Database,
        ErrorCode::NotFound,
        ErrorCode::AlreadyRunning,
        ErrorCode::Cancelled,
        ErrorCode::MuxFailed,
        ErrorCode::SessionExpired,
        ErrorCode::ProbeFailed,
        ErrorCode::Internal,
        ErrorCode::NetworkTimeout,
        ErrorCode::AccessDenied,
        ErrorCode::RemoteNotFound,
        ErrorCode::RateLimited,
        ErrorCode::ServerError,
        ErrorCode::RemoteChanged,
        ErrorCode::ContentEncoding,
        ErrorCode::DiskFull,
        ErrorCode::PermissionDenied,
        ErrorCode::PolicyBlocked,
        ErrorCode::SabrFailed,
        ErrorCode::HlsFailed,
        ErrorCode::DashFailed,
        ErrorCode::FtpFailed,
        ErrorCode::YtdlpMissing,
        ErrorCode::ResolveFailed,
        ErrorCode::ConvertFailed,
        ErrorCode::TorrentFailed,
        ErrorCode::TorrentUnsupported,
        ErrorCode::InvalidState,
        ErrorCode::FileAlreadyExists,
        ErrorCode::RefreshMismatch,
        ErrorCode::ChecksumMismatch,
        ErrorCode::Skipped,
    ];

    /// Returns the uppercase screaming-snake-case string identifier for this error code.
    pub fn as_str(&self) -> &'static str {
        match self {
            ErrorCode::UrlInvalid => "URL_INVALID",
            ErrorCode::PathInvalid => "PATH_INVALID",
            ErrorCode::Network => "NETWORK",
            ErrorCode::HttpNotOk => "HTTP_NOT_OK",
            ErrorCode::RangeNotSupported => "RANGE_NOT_SUPPORTED",
            ErrorCode::Integrity => "INTEGRITY",
            ErrorCode::Io => "IO",
            ErrorCode::Database => "DATABASE",
            ErrorCode::NotFound => "NOT_FOUND",
            ErrorCode::AlreadyRunning => "ALREADY_RUNNING",
            ErrorCode::Cancelled => "CANCELLED",
            ErrorCode::MuxFailed => "MUX_FAILED",
            ErrorCode::SessionExpired => "SESSION_EXPIRED",
            ErrorCode::ProbeFailed => "PROBE_FAILED",
            ErrorCode::Internal => "INTERNAL",
            ErrorCode::NetworkTimeout => "NETWORK_TIMEOUT",
            ErrorCode::AccessDenied => "ACCESS_DENIED",
            ErrorCode::RemoteNotFound => "REMOTE_NOT_FOUND",
            ErrorCode::RateLimited => "RATE_LIMITED",
            ErrorCode::ServerError => "SERVER_ERROR",
            ErrorCode::RemoteChanged => "REMOTE_CHANGED",
            ErrorCode::ContentEncoding => "CONTENT_ENCODING",
            ErrorCode::DiskFull => "DISK_FULL",
            ErrorCode::PermissionDenied => "PERMISSION_DENIED",
            ErrorCode::PolicyBlocked => "POLICY_BLOCKED",
            ErrorCode::SabrFailed => "SABR_FAILED",
            ErrorCode::HlsFailed => "HLS_FAILED",
            ErrorCode::DashFailed => "DASH_FAILED",
            ErrorCode::FtpFailed => "FTP_FAILED",
            ErrorCode::YtdlpMissing => "YTDLP_MISSING",
            ErrorCode::ResolveFailed => "RESOLVE_FAILED",
            ErrorCode::ConvertFailed => "CONVERT_FAILED",
            ErrorCode::TorrentFailed => "TORRENT_FAILED",
            ErrorCode::TorrentUnsupported => "TORRENT_UNSUPPORTED",
            ErrorCode::InvalidState => "INVALID_STATE",
            ErrorCode::FileAlreadyExists => "FILE_ALREADY_EXISTS",
            ErrorCode::RefreshMismatch => "REFRESH_MISMATCH",
            ErrorCode::ChecksumMismatch => "CHECKSUM_MISMATCH",
            ErrorCode::Skipped => "SKIPPED",
        }
    }

    /// Maps any wire code the engine, HTTP layer or FFI emits to its catalogue entry.
    pub fn from_code_str(code: &str) -> Option<Self> {
        if let Some(status) = code
            .strip_prefix("HTTP_")
            .and_then(|n| n.parse::<u16>().ok())
        {
            return Some(match status {
                401 | 403 | 407 => ErrorCode::AccessDenied,
                404 | 410 => ErrorCode::RemoteNotFound,
                416 => ErrorCode::RangeNotSupported,
                429 => ErrorCode::RateLimited,
                500..=599 => ErrorCode::ServerError,
                _ => ErrorCode::HttpNotOk,
            });
        }
        Some(match code {
            "URL_INVALID" => ErrorCode::UrlInvalid,
            "PATH_INVALID" | "IO_NOT_FOUND" => ErrorCode::PathInvalid,
            "NETWORK" | "NET_CONNECT" | "NET_IO" | "NET_EOF" => ErrorCode::Network,
            "NETWORK_TIMEOUT" | "NET_TIMEOUT" | "NET_STALLED" => ErrorCode::NetworkTimeout,
            "HTTP_NOT_OK" => ErrorCode::HttpNotOk,
            "RANGE_NOT_SUPPORTED" | "RANGE_IGNORED" | "RANGE_MISMATCH" => {
                ErrorCode::RangeNotSupported
            }
            "INTEGRITY" => ErrorCode::Integrity,
            "IO" => ErrorCode::Io,
            "DATABASE" | "ENGINE_DB" | "STORAGE_FAILED" => ErrorCode::Database,
            "NOT_FOUND" => ErrorCode::NotFound,
            "ALREADY_RUNNING" => ErrorCode::AlreadyRunning,
            "CANCELLED" => ErrorCode::Cancelled,
            "MUX_FAILED" => ErrorCode::MuxFailed,
            "SESSION_EXPIRED" => ErrorCode::SessionExpired,
            "PROBE_FAILED" => ErrorCode::ProbeFailed,
            "INTERNAL" => ErrorCode::Internal,
            "ACCESS_DENIED" => ErrorCode::AccessDenied,
            "REMOTE_NOT_FOUND" => ErrorCode::RemoteNotFound,
            "RATE_LIMITED" => ErrorCode::RateLimited,
            "SERVER_ERROR" => ErrorCode::ServerError,
            "REMOTE_CHANGED" => ErrorCode::RemoteChanged,
            "CONTENT_ENCODING" => ErrorCode::ContentEncoding,
            "DISK_FULL" | "IO_DISK_FULL" => ErrorCode::DiskFull,
            "PERMISSION_DENIED" | "IO_PERMISSION" => ErrorCode::PermissionDenied,
            "POLICY_BLOCKED" => ErrorCode::PolicyBlocked,
            "SABR_FAILED" | "SABR_ERROR" => ErrorCode::SabrFailed,
            "HLS_FAILED" | "HLS_ERROR" => ErrorCode::HlsFailed,
            "DASH_FAILED" | "DASH_ERROR" => ErrorCode::DashFailed,
            "FTP_FAILED" | "FTP_ERROR" => ErrorCode::FtpFailed,
            "YTDLP_MISSING" => ErrorCode::YtdlpMissing,
            "RESOLVE_FAILED" => ErrorCode::ResolveFailed,
            "CONVERT_FAILED" => ErrorCode::ConvertFailed,
            "TORRENT_FAILED" => ErrorCode::TorrentFailed,
            "TORRENT_UNSUPPORTED" => ErrorCode::TorrentUnsupported,
            "INVALID_STATE" => ErrorCode::InvalidState,
            "FILE_ALREADY_EXISTS" => ErrorCode::FileAlreadyExists,
            "REFRESH_MISMATCH" => ErrorCode::RefreshMismatch,
            "CHECKSUM_MISMATCH" => ErrorCode::ChecksumMismatch,
            "SKIPPED" => ErrorCode::Skipped,
            _ => return None,
        })
    }

    /// Returns a human-friendly user-facing message corresponding to this error code.
    pub fn user_facing_message(&self) -> &'static str {
        match self {
            ErrorCode::UrlInvalid => "The address is not a valid download link.",
            ErrorCode::PathInvalid => "The download folder does not exist or cannot be used.",
            ErrorCode::Network => {
                "The connection to the server was lost. Resume to continue where it stopped."
            }
            ErrorCode::NetworkTimeout => {
                "The server stopped responding. Resume to continue where it stopped."
            }
            ErrorCode::HttpNotOk => "The server refused the request.",
            ErrorCode::AccessDenied => {
                "The server denied access. The link may need a login or a fresh address."
            }
            ErrorCode::RemoteNotFound => "The file no longer exists at this address.",
            ErrorCode::RateLimited => "The server is limiting requests. Try again later.",
            ErrorCode::ServerError => "The server had an internal error. Try again later.",
            ErrorCode::RangeNotSupported => {
                "The server cannot resume partial downloads, so this one must restart."
            }
            ErrorCode::RemoteChanged => {
                "The file changed on the server while downloading; it must restart."
            }
            ErrorCode::ContentEncoding => {
                "The server sent compressed data that cannot be downloaded safely in parts."
            }
            ErrorCode::Integrity => {
                "The downloaded data did not match the expected size and was not saved."
            }
            ErrorCode::Io => "Reading or writing the file on this computer failed.",
            ErrorCode::DiskFull => "There is not enough free disk space for this file.",
            ErrorCode::PermissionDenied => "DownloadForge is not allowed to write to that folder.",
            ErrorCode::Database => "The download list could not be saved.",
            ErrorCode::NotFound => "This download no longer exists.",
            ErrorCode::AlreadyRunning => "This download is already running.",
            ErrorCode::Cancelled => "The download was stopped.",
            ErrorCode::MuxFailed => "Joining the video and audio tracks failed (FFmpeg).",
            ErrorCode::SessionExpired => {
                "The streaming session expired. Open the video in the browser again to restart."
            }
            ErrorCode::SabrFailed => "The YouTube stream download failed.",
            ErrorCode::HlsFailed => "The HLS stream download failed.",
            ErrorCode::DashFailed => "The DASH stream download failed.",
            ErrorCode::FtpFailed => "The FTP server reported an error.",
            ErrorCode::YtdlpMissing => {
                "Extended site support needs yt-dlp. Install it (e.g. `sudo apt install yt-dlp`) or set its path in Options."
            }
            ErrorCode::ResolveFailed => "yt-dlp could not find a downloadable video on this page.",
            ErrorCode::ConvertFailed => "Downloaded, but the conversion failed; the downloaded file was kept.",
            ErrorCode::TorrentFailed => "The torrent could not be downloaded.",
            ErrorCode::TorrentUnsupported => "This build of DownloadForge has no torrent support.",
            ErrorCode::ProbeFailed => "Could not reach the server to check the file.",
            ErrorCode::PolicyBlocked => {
                "Blocked for safety: a browser link pointed to this computer or a private network."
            }
            ErrorCode::InvalidState => {
                "That action is not possible in the download's current state."
            }
            ErrorCode::FileAlreadyExists => {
                "A file with the same name already exists in the destination folder."
            }
            ErrorCode::RefreshMismatch => {
                "The refreshed link points to a different file or size and cannot be used."
            }
            ErrorCode::ChecksumMismatch => "The downloaded file failed the checksum verification.",
            ErrorCode::Skipped => "This entry was skipped (unavailable or does not match requested quality).",
            ErrorCode::Internal => "An unexpected internal error occurred.",
        }
    }
}

impl std::fmt::Display for ErrorCode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.as_str())
    }
}

/// Representation of an individual connection segment in the IDM-style visualizer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VisualizerSegment {
    pub index: u32,
    pub start: u64,
    pub end: u64,
    pub downloaded: u64,
    pub done: bool,
}

/// Real-time progress snapshot for a download job.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressSnapshot {
    pub total_bytes: u64,
    pub downloaded_bytes: u64,
    pub speed_bytes_per_sec: u64,
    pub percent: f64,
    pub segments: Vec<VisualizerSegment>,
}

/// Download job metadata summary returned in listing and status queries.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JobInfo {
    pub id: String,
    pub url: String,
    pub filename: String,
    pub directory: String,
    pub final_path: Option<String>,
    pub total_bytes: u64,
    pub downloaded_bytes: u64,
    pub status: String,
    pub error_code: Option<String>,
    pub error_message: Option<String>,
    pub category: String,
}

/// Incoming commands recognized by DownloadForge.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum Command {
    Add {
        url: String,
        filename: Option<String>,
        directory: String,
        connections: Option<u32>,
        headers: Option<HashMap<String, String>>,
    },
    AddAdaptive {
        video_url: String,
        audio_url: String,
        filename: Option<String>,
        directory: String,
        connections: Option<u32>,
        headers: Option<HashMap<String, String>>,
    },
    AddSabr {
        sabr_json: String,
        filename: Option<String>,
        directory: String,
        headers: Option<HashMap<String, String>>,
    },
    Start {
        job_id: String,
    },
    Pause {
        job_id: String,
    },
    Stop {
        job_id: String,
    },
    StopAll,
    Remove {
        job_id: String,
    },
    GetStatus {
        job_id: String,
    },
    ListJobs,
    SetSpeedLimit {
        bytes_per_sec: u64,
    },
    SetCategory {
        job_id: String,
        category: String,
    },
    SetSetting {
        key: String,
        value: String,
    },
    GetSetting {
        key: String,
    },
    AddSiteCredential {
        pattern: String,
        username: String,
        password: Option<String>,
        token: Option<String>,
    },
    RemoveSiteCredential {
        id: i64,
    },
}

/// Outgoing events emitted by DownloadForge.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum Event {
    JobQueued {
        job_id: String,
    },
    JobProbing {
        job_id: String,
    },
    JobDownloading {
        job_id: String,
        total_bytes: u64,
        downloaded_bytes: u64,
        speed_bytes_per_sec: u64,
        percent: f64,
        segments: Vec<VisualizerSegment>,
    },
    JobPaused {
        job_id: String,
        downloaded_bytes: u64,
        total_bytes: u64,
    },
    JobStopped {
        job_id: String,
        downloaded_bytes: u64,
        total_bytes: u64,
    },
    JobAssembling {
        job_id: String,
        percent: f64,
    },
    JobVerifying {
        job_id: String,
    },
    JobComplete {
        job_id: String,
        final_path: String,
        total_bytes: u64,
    },
    JobError {
        job_id: String,
        code: ErrorCode,
        message: String,
    },
    SpeedReport {
        total_speed_bytes_per_sec: u64,
        active_count: u32,
    },
    SettingChanged {
        key: String,
        value: String,
    },
}
