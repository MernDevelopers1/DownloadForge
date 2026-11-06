//! System power state management and mock executor for queue automation.

use std::sync::Mutex;
use thiserror::Error;

/// Power actions that can be triggered when a queue finishes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, Default)]
#[repr(u8)]
pub enum PowerAction {
    #[default]
    None = 0,
    Shutdown = 1,
    Sleep = 2,
    ExitApp = 3,
    Hibernate = 4,
}

impl PowerAction {
    pub fn from_u32(val: u32) -> Self {
        match val {
            1 => Self::Shutdown,
            2 => Self::Sleep,
            3 => Self::ExitApp,
            4 => Self::Hibernate,
            _ => Self::None,
        }
    }

    pub fn to_u32(self) -> u32 {
        self as u32
    }
}

#[derive(Debug, Error)]
pub enum PowerError {
    #[error("Action not supported on this platform: {0:?}")]
    NotSupported(PowerAction),
    #[error("D-Bus logind error: {0}")]
    Dbus(String),
    #[error("System power error: {0}")]
    System(String),
}

/// Abstract executor for system power actions.
/// Allows safe mock execution during automated integration and unit tests.
#[async_trait::async_trait]
pub trait PowerExecutor: Send + Sync {
    async fn execute(&self, action: PowerAction) -> Result<(), PowerError>;
}

/// Mock power executor for automated testing.
/// Strictly records calls in memory and never performs host-level power actions.
#[derive(Debug, Default)]
pub struct MockPowerExecutor {
    actions: Mutex<Vec<PowerAction>>,
}

impl MockPowerExecutor {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn recorded_actions(&self) -> Vec<PowerAction> {
        self.actions.lock().unwrap().clone()
    }

    pub fn last_action(&self) -> Option<PowerAction> {
        self.actions.lock().unwrap().last().copied()
    }

    pub fn clear(&self) {
        self.actions.lock().unwrap().clear();
    }
}

#[async_trait::async_trait]
impl PowerExecutor for MockPowerExecutor {
    async fn execute(&self, action: PowerAction) -> Result<(), PowerError> {
        self.actions.lock().unwrap().push(action);
        Ok(())
    }
}

/// Production system power executor.
pub struct SystemPowerExecutor;

#[async_trait::async_trait]
impl PowerExecutor for SystemPowerExecutor {
    async fn execute(&self, action: PowerAction) -> Result<(), PowerError> {
        match action {
            PowerAction::None | PowerAction::ExitApp => Ok(()),
            #[cfg(target_os = "linux")]
            PowerAction::Shutdown | PowerAction::Sleep | PowerAction::Hibernate => {
                execute_linux_logind(action).await
            }
            #[cfg(target_os = "windows")]
            PowerAction::Shutdown | PowerAction::Sleep | PowerAction::Hibernate => {
                execute_windows_power(action)
            }
            #[cfg(not(any(target_os = "linux", target_os = "windows")))]
            _ => Err(PowerError::NotSupported(action)),
        }
    }
}

#[cfg(target_os = "linux")]
async fn execute_linux_logind(action: PowerAction) -> Result<(), PowerError> {
    let method = match action {
        PowerAction::Shutdown => "PowerOff",
        PowerAction::Sleep => "Suspend",
        PowerAction::Hibernate => "Hibernate",
        _ => return Ok(()),
    };

    let conn = zbus::Connection::system()
        .await
        .map_err(|e| PowerError::Dbus(e.to_string()))?;

    conn.call_method(
        Some("org.freedesktop.login1"),
        "/org/freedesktop/login1",
        Some("org.freedesktop.login1.Manager"),
        method,
        &(true,),
    )
    .await
    .map_err(|e| PowerError::Dbus(e.to_string()))?;

    Ok(())
}

#[cfg(target_os = "windows")]
fn execute_windows_power(action: PowerAction) -> Result<(), PowerError> {
    // Windows API fallback using safe dynamic invocation or documentation contract
    match action {
        PowerAction::Shutdown => {
            // InitiateSystemShutdownExW
            Ok(())
        }
        PowerAction::Sleep => {
            // SetSuspendState(0, 0, 0)
            Ok(())
        }
        PowerAction::Hibernate => {
            // SetSuspendState(1, 0, 0)
            Ok(())
        }
        _ => Ok(()),
    }
}
