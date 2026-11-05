//! `download-api`: Unified command, event, error-code, and model definitions
//! shared between bridge, desktop, and core engine.
//!
//! Pure serde types with zero I/O dependencies for rapid compilation and ABI stability.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// API protocol version constant. Incremented when wire protocol or schema contracts evolve.
pub const API_VERSION: u32 = 1;

/// Central source of truth for DownloadForge error codes.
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
}

impl ErrorCode {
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
        }
    }

    /// Parses an error code string into an `ErrorCode` enum variant.
    pub fn from_code_str(code: &str) -> Option<Self> {
        match code {
            "URL_INVALID" => Some(ErrorCode::UrlInvalid),
            "PATH_INVALID" => Some(ErrorCode::PathInvalid),
            "NETWORK" => Some(ErrorCode::Network),
            "HTTP_NOT_OK" => Some(ErrorCode::HttpNotOk),
            "RANGE_NOT_SUPPORTED" => Some(ErrorCode::RangeNotSupported),
            "INTEGRITY" => Some(ErrorCode::Integrity),
            "IO" => Some(ErrorCode::Io),
            "DATABASE" | "ENGINE_DB" | "STORAGE_FAILED" => Some(ErrorCode::Database),
            "NOT_FOUND" => Some(ErrorCode::NotFound),
            "ALREADY_RUNNING" => Some(ErrorCode::AlreadyRunning),
            "CANCELLED" => Some(ErrorCode::Cancelled),
            "MUX_FAILED" => Some(ErrorCode::MuxFailed),
            "SESSION_EXPIRED" => Some(ErrorCode::SessionExpired),
            "PROBE_FAILED" => Some(ErrorCode::ProbeFailed),
            "INTERNAL" => Some(ErrorCode::Internal),
            _ => None,
        }
    }

    /// Returns a human-friendly user-facing message corresponding to this error code.
    pub fn user_facing_message(&self) -> &'static str {
        match self {
            ErrorCode::UrlInvalid => "The provided URL is invalid or malformed.",
            ErrorCode::PathInvalid => "Destination directory path is invalid or unwritable.",
            ErrorCode::Network => "Network connection lost or server unreachable.",
            ErrorCode::HttpNotOk => "Remote server returned an HTTP error status code.",
            ErrorCode::RangeNotSupported => "Server does not support HTTP byte-range segmentation.",
            ErrorCode::Integrity => {
                "Downloaded data length or checksum does not match expected size."
            }
            ErrorCode::Io => "A local filesystem read or write operation failed.",
            ErrorCode::Database => "Download database persistence operation failed.",
            ErrorCode::NotFound => "The requested download task was not found.",
            ErrorCode::AlreadyRunning => {
                "The requested download task is already actively transferring."
            }
            ErrorCode::Cancelled => "The download was cancelled or stopped by user request.",
            ErrorCode::MuxFailed => {
                "FFmpeg media muxing pipeline failed to combine audio and video tracks."
            }
            ErrorCode::SessionExpired => {
                "Streaming session expired; live or temporary sessions cannot be resumed."
            }
            ErrorCode::ProbeFailed => "Failed to connect and probe server capabilities.",
            ErrorCode::Internal => "An unexpected engine internal error occurred.",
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
}
