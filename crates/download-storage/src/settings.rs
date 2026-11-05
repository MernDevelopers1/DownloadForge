//! Typed settings schema, defaults, and persistence helpers for DownloadForge.

use serde::{Deserialize, Serialize};

/// High-level application settings with strongly-typed properties and standard defaults.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TypedSettings {
    pub max_connections_per_download: u32,
    pub max_connections_per_server: u32,
    pub global_speed_limit_kbps: u64,
    pub file_exists_policy: String, // "rename", "overwrite", "ask"
    pub default_download_directory: String,
    pub temporary_directory: String,
    pub monitor_clipboard: bool,
    pub show_file_info_dialog: bool,
    pub start_on_login: bool,
    pub antivirus_enabled: bool,
    pub antivirus_command: String,
    pub antivirus_args: String,
}

impl Default for TypedSettings {
    fn default() -> Self {
        Self {
            max_connections_per_download: 8,
            max_connections_per_server: 4,
            global_speed_limit_kbps: 0,
            file_exists_policy: "rename".to_string(),
            default_download_directory: String::new(),
            temporary_directory: String::new(),
            monitor_clipboard: true,
            show_file_info_dialog: true,
            start_on_login: false,
            antivirus_enabled: false,
            antivirus_command: String::new(),
            antivirus_args: String::new(),
        }
    }
}

impl TypedSettings {
    /// Maps a known key name to its default string representation.
    pub fn default_for_key(key: &str) -> Option<String> {
        let def = Self::default();
        match key {
            "connection.max_connections_per_download" | "max_connections_per_download" => {
                Some(def.max_connections_per_download.to_string())
            }
            "connection.max_connections_per_server" | "max_connections_per_server" => {
                Some(def.max_connections_per_server.to_string())
            }
            "connection.global_speed_limit_kbps" | "global_speed_limit_kbps" | "speed_limit" => {
                Some(def.global_speed_limit_kbps.to_string())
            }
            "downloads.duplicate_policy" | "file_exists_policy" | "duplicate_policy" => {
                Some(def.file_exists_policy)
            }
            "downloads.default_directory" | "default_download_directory" => {
                Some(def.default_download_directory)
            }
            "downloads.temporary_directory" | "temporary_directory" => {
                Some(def.temporary_directory)
            }
            "general.monitor_clipboard" | "monitor_clipboard" => {
                Some(def.monitor_clipboard.to_string())
            }
            "general.show_file_info_dialog" | "show_file_info_dialog" => {
                Some(def.show_file_info_dialog.to_string())
            }
            "general.start_on_login" | "start_on_login" => Some(def.start_on_login.to_string()),
            "antivirus.enabled" | "antivirus_enabled" => Some(def.antivirus_enabled.to_string()),
            "antivirus.command" | "antivirus_command" => Some(def.antivirus_command),
            "antivirus.args" | "antivirus_args" => Some(def.antivirus_args),
            _ => None,
        }
    }
}
