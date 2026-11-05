//! Post-download action execution and antivirus scanner hooks.

use std::path::Path;
use std::process::{Command, ExitStatus};
use tracing::{error, info};

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PostDownloadConfig {
    pub open_file: bool,
    pub open_folder: bool,
    pub antivirus_enabled: bool,
    pub antivirus_command: String,
    pub antivirus_args: String,
}

impl PostDownloadConfig {
    /// True when at least one action would run.
    pub fn is_enabled(&self) -> bool {
        self.open_file
            || self.open_folder
            || (self.antivirus_enabled && !self.antivirus_command.trim().is_empty())
    }
}

/// Executes post-download hooks safely for a completed file. Blocking: the engine calls it
/// through `DownloadEngine::run_post_download_hooks`, which moves it off the async runtime.
pub fn execute_post_download_hooks(
    file_path: &Path,
    config: &PostDownloadConfig,
) -> Result<(), std::io::Error> {
    if !file_path.exists() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "target file does not exist",
        ));
    }

    // 1. Antivirus scanner execution
    if config.antivirus_enabled && !config.antivirus_command.trim().is_empty() {
        let status =
            run_antivirus_scan(&config.antivirus_command, &config.antivirus_args, file_path)?;
        if status.success() {
            info!(
                "Antivirus scanner '{}' exited with status: {}",
                config.antivirus_command, status
            );
        } else {
            // Scanners report a detection through a non-zero exit code.
            error!(
                "Antivirus scanner '{}' flagged or failed on {:?}: {}",
                config.antivirus_command, file_path, status
            );
        }
    }

    // 2. Open file
    if config.open_file {
        if let Err(e) = launch_open_target(file_path) {
            error!("Failed to open completed file: {e}");
        }
    }

    // 3. Open containing folder
    if config.open_folder {
        if let Some(parent) = file_path.parent() {
            if let Err(e) = launch_open_target(parent) {
                error!("Failed to open completed folder: {e}");
            }
        }
    }

    Ok(())
}

/// Runs user-configured antivirus command safely using std::process::Command without shell interpolation.
pub fn run_antivirus_scan(
    program: &str,
    extra_args: &str,
    target_path: &Path,
) -> Result<ExitStatus, std::io::Error> {
    let mut cmd = Command::new(program);

    for arg in extra_args.split_whitespace() {
        cmd.arg(arg);
    }

    // Pass file path strictly as a single argument (A5 / P3-9 contract)
    cmd.arg(target_path);
    cmd.status()
}

/// Opens a file or directory using standard OS shell launcher.
pub fn launch_open_target(path: &Path) -> Result<ExitStatus, std::io::Error> {
    #[cfg(target_os = "windows")]
    {
        Command::new("explorer.exe").arg(path).status()
    }
    #[cfg(target_os = "macos")]
    {
        Command::new("open").arg(path).status()
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        Command::new("xdg-open").arg(path).status()
    }
}
