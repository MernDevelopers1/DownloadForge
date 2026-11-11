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

/// Win32 structures, compiled on every platform so their layout is tested on Linux CI too.
#[allow(
    non_snake_case,
    non_camel_case_types,
    clippy::upper_case_acronyms,
    dead_code
)]
mod win32_types {
    pub type BOOL = i32;
    /// `BOOLEAN` is one byte (SetSuspendState), not `BOOL`.
    pub type BOOLEAN = u8;
    pub type DWORD = u32;

    /// `LUID` is two 32-bit halves with 4-byte alignment. Phase 9 review: an `i64` made
    /// `TOKEN_PRIVILEGES` 8-aligned, so Windows read the privilege from the wrong offset.
    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    pub struct LUID {
        pub LowPart: u32,
        pub HighPart: i32,
    }

    #[repr(C)]
    pub struct LUID_AND_ATTRIBUTES {
        pub Luid: LUID,
        pub Attributes: DWORD,
    }

    #[repr(C)]
    pub struct TOKEN_PRIVILEGES {
        pub PrivilegeCount: DWORD,
        pub Privileges: [LUID_AND_ATTRIBUTES; 1],
    }

    pub const SE_PRIVILEGE_ENABLED: DWORD = 0x00000002;
    pub const TOKEN_ADJUST_PRIVILEGES: DWORD = 0x0020;
    pub const TOKEN_QUERY: DWORD = 0x0008;
    pub const ERROR_NOT_ALL_ASSIGNED: DWORD = 1300;
    pub const SHTDN_REASON_MAJOR_APPLICATION: DWORD = 0x00040000;
    pub const SHTDN_REASON_MINOR_OTHER: DWORD = 0x00000001;
    pub const SHTDN_REASON_FLAG_PLANNED: DWORD = 0x40000000;
}

#[cfg(target_os = "windows")]
#[allow(non_snake_case, clippy::upper_case_acronyms)]
mod win32 {
    pub use super::win32_types::*;
    use std::ffi::c_void;

    pub type HANDLE = *mut c_void;
    pub type LPCWSTR = *const u16;

    #[link(name = "advapi32")]
    extern "system" {
        pub fn OpenProcessToken(
            ProcessHandle: HANDLE,
            DesiredAccess: DWORD,
            TokenHandle: *mut HANDLE,
        ) -> BOOL;
        pub fn LookupPrivilegeValueW(
            lpSystemName: LPCWSTR,
            lpName: LPCWSTR,
            lpLuid: *mut LUID,
        ) -> BOOL;
        pub fn AdjustTokenPrivileges(
            TokenHandle: HANDLE,
            DisableAllPrivileges: BOOL,
            NewState: *const TOKEN_PRIVILEGES,
            BufferLength: DWORD,
            PreviousState: *mut c_void,
            ReturnLength: *mut DWORD,
        ) -> BOOL;
        pub fn InitiateSystemShutdownExW(
            lpMachineName: LPCWSTR,
            lpMessage: LPCWSTR,
            dwTimeout: DWORD,
            bForceAppsClosed: BOOL,
            bRebootAfterShutdown: BOOL,
            dwReason: DWORD,
        ) -> BOOL;
    }

    #[link(name = "kernel32")]
    extern "system" {
        pub fn GetCurrentProcess() -> HANDLE;
        pub fn CloseHandle(hObject: HANDLE) -> BOOL;
        pub fn GetLastError() -> DWORD;
    }

    #[link(name = "powrprof")]
    extern "system" {
        pub fn SetSuspendState(
            bHibernate: BOOLEAN,
            bForce: BOOLEAN,
            bWakeupEventsDisabled: BOOLEAN,
        ) -> BOOLEAN;
    }
}

#[cfg(target_os = "windows")]
fn enable_shutdown_privilege() -> bool {
    use win32::*;
    unsafe {
        let mut token: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(
            GetCurrentProcess(),
            TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY,
            &mut token,
        ) == 0
        {
            return false;
        }
        let priv_name: Vec<u16> = "SeShutdownPrivilege\0".encode_utf16().collect();
        let mut luid = LUID::default();
        if LookupPrivilegeValueW(std::ptr::null(), priv_name.as_ptr(), &mut luid) == 0 {
            CloseHandle(token);
            return false;
        }
        let tp = TOKEN_PRIVILEGES {
            PrivilegeCount: 1,
            Privileges: [LUID_AND_ATTRIBUTES {
                Luid: luid,
                Attributes: SE_PRIVILEGE_ENABLED,
            }],
        };
        let ok =
            AdjustTokenPrivileges(token, 0, &tp, 0, std::ptr::null_mut(), std::ptr::null_mut());
        // A nonzero return can still mean "not assigned"; only GetLastError tells.
        let assigned = ok != 0 && GetLastError() != ERROR_NOT_ALL_ASSIGNED;
        CloseHandle(token);
        assigned
    }
}

#[cfg(target_os = "windows")]
fn execute_windows_power(action: PowerAction) -> Result<(), PowerError> {
    use win32::*;
    match action {
        PowerAction::None | PowerAction::ExitApp => Ok(()),
        PowerAction::Sleep => {
            // SetSuspendState needs SeShutdownPrivilege too.
            let _ = enable_shutdown_privilege();
            let res = unsafe { SetSuspendState(0, 0, 0) };
            if res != 0 {
                Ok(())
            } else {
                let err = unsafe { GetLastError() };
                Err(PowerError::System(format!(
                    "SetSuspendState(Sleep) failed: {err}"
                )))
            }
        }
        PowerAction::Hibernate => {
            let _ = enable_shutdown_privilege();
            let res = unsafe { SetSuspendState(1, 0, 0) };
            if res != 0 {
                Ok(())
            } else {
                let err = unsafe { GetLastError() };
                Err(PowerError::System(format!(
                    "SetSuspendState(Hibernate) failed: {err}"
                )))
            }
        }
        PowerAction::Shutdown => {
            if !enable_shutdown_privilege() {
                let err = unsafe { GetLastError() };
                return Err(PowerError::System(format!(
                    "SeShutdownPrivilege could not be enabled: {err}"
                )));
            }
            let reason = SHTDN_REASON_MAJOR_APPLICATION
                | SHTDN_REASON_MINOR_OTHER
                | SHTDN_REASON_FLAG_PLANNED;
            let msg: Vec<u16> = "DownloadForge queue completed.\0".encode_utf16().collect();
            let res = unsafe {
                InitiateSystemShutdownExW(
                    std::ptr::null(),
                    msg.as_ptr(),
                    0, // 0 sec timeout (dialog already counted down)
                    0, // never force-close apps: unsaved work elsewhere must not be lost
                    0, // do not reboot
                    reason,
                )
            };
            if res != 0 {
                Ok(())
            } else {
                let err = unsafe { GetLastError() };
                Err(PowerError::System(format!(
                    "InitiateSystemShutdownExW failed: {err}"
                )))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::win32_types::*;
    use std::mem::{align_of, offset_of, size_of};

    /// Phase 9 review: the layout Windows' AdjustTokenPrivileges reads (winnt.h): LUID is 8
    /// bytes with 4-byte alignment, so the privilege array starts at offset 4.
    #[test]
    fn win32_token_privileges_match_the_windows_layout() {
        assert_eq!(size_of::<LUID>(), 8);
        assert_eq!(align_of::<LUID>(), 4);
        assert_eq!(size_of::<LUID_AND_ATTRIBUTES>(), 12);
        assert_eq!(offset_of!(TOKEN_PRIVILEGES, Privileges), 4);
        assert_eq!(size_of::<TOKEN_PRIVILEGES>(), 16);
        assert_eq!(size_of::<BOOLEAN>(), 1);
    }
}
