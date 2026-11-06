use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DownloadStatus {
    Created,
    Queued,
    Probing,
    Downloading,
    #[serde(rename = "retrywait")]
    RetryWait,
    Assembling,
    Verifying,
    Complete,
    Paused,
    Cancelled,
    Error,
    Removed,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("invalid download state transition from {from:?} to {to:?}")]
pub struct StateTransitionError {
    pub from: DownloadStatus,
    pub to: DownloadStatus,
}

impl DownloadStatus {
    pub const STOPPED: DownloadStatus = DownloadStatus::Cancelled;
    pub const CANCELLED: DownloadStatus = DownloadStatus::Cancelled;

    /// Returns true if this job is actively downloading, queued, paused, or in-flight (not Complete or Removed).
    pub fn is_active(&self) -> bool {
        !matches!(self, DownloadStatus::Complete | DownloadStatus::Removed)
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            DownloadStatus::Created => "created",
            DownloadStatus::Queued => "queued",
            DownloadStatus::Probing => "probing",
            DownloadStatus::Downloading => "downloading",
            DownloadStatus::RetryWait => "retrywait",
            DownloadStatus::Assembling => "assembling",
            DownloadStatus::Verifying => "verifying",
            DownloadStatus::Complete => "complete",
            DownloadStatus::Paused => "paused",
            DownloadStatus::Cancelled => "cancelled",
            DownloadStatus::Error => "error",
            DownloadStatus::Removed => "removed",
        }
    }

    pub fn from_str_opt(s: &str) -> Option<Self> {
        match s {
            "created" => Some(DownloadStatus::Created),
            "queued" => Some(DownloadStatus::Queued),
            "probing" => Some(DownloadStatus::Probing),
            "downloading" => Some(DownloadStatus::Downloading),
            "retrywait" | "retry_wait" => Some(DownloadStatus::RetryWait),
            "assembling" => Some(DownloadStatus::Assembling),
            "verifying" => Some(DownloadStatus::Verifying),
            "complete" => Some(DownloadStatus::Complete),
            "paused" => Some(DownloadStatus::Paused),
            "cancelled" | "stopped" => Some(DownloadStatus::Cancelled),
            "error" => Some(DownloadStatus::Error),
            "removed" => Some(DownloadStatus::Removed),
            _ => None,
        }
    }
}

/// Enforces the formal state machine transitions:
/// `Created → Queued → Probing → Downloading ⇄ RetryWait → Assembling → Verifying → Complete`,
/// plus `Paused`, `Cancelled/Stopped`, `Error` and `Removed`.
pub fn transition(from: DownloadStatus, to: DownloadStatus) -> Result<(), StateTransitionError> {
    if from == to {
        return Ok(());
    }

    let is_valid = match from {
        DownloadStatus::Created => matches!(
            to,
            DownloadStatus::Queued | DownloadStatus::Cancelled | DownloadStatus::Removed
        ),
        DownloadStatus::Queued => matches!(
            to,
            DownloadStatus::Probing
                | DownloadStatus::Downloading
                | DownloadStatus::Paused
                | DownloadStatus::Cancelled
                | DownloadStatus::Error
                | DownloadStatus::Removed
        ),
        DownloadStatus::Probing => matches!(
            to,
            DownloadStatus::Downloading
                | DownloadStatus::RetryWait
                | DownloadStatus::Paused
                | DownloadStatus::Cancelled
                | DownloadStatus::Error
                | DownloadStatus::Removed
        ),
        DownloadStatus::Downloading => matches!(
            to,
            DownloadStatus::RetryWait
                | DownloadStatus::Assembling
                | DownloadStatus::Verifying
                | DownloadStatus::Complete
                | DownloadStatus::Paused
                | DownloadStatus::Cancelled
                | DownloadStatus::Error
                | DownloadStatus::Removed
        ),
        // `Downloading ⇄ RetryWait → Assembling`: a retried segment can be the last one, so the
        // job may go straight from a retry to assembly.
        DownloadStatus::RetryWait => matches!(
            to,
            DownloadStatus::Downloading
                | DownloadStatus::Assembling
                | DownloadStatus::Probing
                | DownloadStatus::Paused
                | DownloadStatus::Cancelled
                | DownloadStatus::Error
                | DownloadStatus::Removed
        ),
        DownloadStatus::Assembling => matches!(
            to,
            DownloadStatus::Verifying
                | DownloadStatus::Complete
                | DownloadStatus::Paused
                | DownloadStatus::Cancelled
                | DownloadStatus::Error
                | DownloadStatus::Removed
        ),
        DownloadStatus::Verifying => matches!(
            to,
            DownloadStatus::Complete
                | DownloadStatus::Cancelled
                | DownloadStatus::Error
                | DownloadStatus::Removed
        ),
        DownloadStatus::Complete => {
            matches!(to, DownloadStatus::Queued | DownloadStatus::Removed)
        }
        DownloadStatus::Paused => matches!(
            to,
            DownloadStatus::Queued
                | DownloadStatus::Downloading
                | DownloadStatus::Cancelled
                | DownloadStatus::Removed
        ),
        DownloadStatus::Cancelled => matches!(
            to,
            DownloadStatus::Queued | DownloadStatus::Downloading | DownloadStatus::Removed
        ),
        DownloadStatus::Error => matches!(
            to,
            DownloadStatus::Queued | DownloadStatus::Downloading | DownloadStatus::Removed
        ),
        DownloadStatus::Removed => false,
    };

    if is_valid {
        Ok(())
    } else {
        Err(StateTransitionError { from, to })
    }
}
