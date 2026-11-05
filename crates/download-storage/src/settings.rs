//! Typed settings schema, defaults, and persistence helpers for DownloadForge.
//!
//! Every setting has exactly one canonical key (stored in the `settings` table) plus optional
//! legacy aliases. Writes are normalised to the canonical key and type-checked, so a value
//! written under an alias is the value read back by [`TypedSettings`].

use serde::{Deserialize, Serialize};

/// Value type of a setting, used to reject malformed writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingKind {
    /// Unsigned integer in `min..=max`.
    UInt {
        min: u64,
        max: u64,
    },
    Bool,
    /// One of `rename`, `overwrite`, `ask`.
    FileExistsPolicy,
    Text,
}

/// `(canonical key, aliases, kind)`.
const SCHEMA: &[(&str, &[&str], SettingKind)] = &[
    (
        "connection.max_connections_per_download",
        &["max_connections_per_download"],
        SettingKind::UInt { min: 1, max: 32 },
    ),
    (
        "connection.max_connections_per_server",
        &["max_connections_per_server"],
        SettingKind::UInt { min: 1, max: 64 },
    ),
    (
        "connection.global_speed_limit_kbps",
        &["global_speed_limit_kbps", "speed_limit"],
        SettingKind::UInt {
            min: 0,
            max: u32::MAX as u64,
        },
    ),
    (
        "downloads.duplicate_policy",
        &["file_exists_policy", "duplicate_policy"],
        SettingKind::FileExistsPolicy,
    ),
    (
        "downloads.default_directory",
        &["default_download_directory"],
        SettingKind::Text,
    ),
    (
        "downloads.temporary_directory",
        &["temporary_directory"],
        SettingKind::Text,
    ),
    ("downloads.open_file_on_complete", &[], SettingKind::Bool),
    ("downloads.open_folder_on_complete", &[], SettingKind::Bool),
    (
        "general.monitor_clipboard",
        &["monitor_clipboard"],
        SettingKind::Bool,
    ),
    (
        "general.show_file_info_dialog",
        &["show_file_info_dialog"],
        SettingKind::Bool,
    ),
    (
        "general.start_on_login",
        &["start_on_login"],
        SettingKind::Bool,
    ),
    (
        "antivirus.enabled",
        &["antivirus_enabled"],
        SettingKind::Bool,
    ),
    (
        "antivirus.command",
        &["antivirus_command"],
        SettingKind::Text,
    ),
    ("antivirus.args", &["antivirus_args"], SettingKind::Text),
];

/// Why a setting write was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingError {
    UnknownKey(String),
    InvalidValue { key: &'static str, value: String },
}

impl std::fmt::Display for SettingError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SettingError::UnknownKey(k) => write!(f, "unknown setting '{k}'"),
            SettingError::InvalidValue { key, value } => {
                write!(f, "invalid value '{value}' for setting '{key}'")
            }
        }
    }
}

impl std::error::Error for SettingError {}

/// High-level application settings with strongly-typed properties and standard defaults.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TypedSettings {
    pub max_connections_per_download: u32,
    pub max_connections_per_server: u32,
    pub global_speed_limit_kbps: u64,
    pub file_exists_policy: String, // "rename", "overwrite", "ask"
    pub default_download_directory: String,
    pub temporary_directory: String,
    pub open_file_on_complete: bool,
    pub open_folder_on_complete: bool,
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
            open_file_on_complete: false,
            open_folder_on_complete: false,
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
    /// Maps a canonical key or alias to the canonical key.
    pub fn canonical_key(key: &str) -> Option<&'static str> {
        SCHEMA
            .iter()
            .find(|(canon, aliases, _)| *canon == key || aliases.contains(&key))
            .map(|(canon, _, _)| *canon)
    }

    /// Canonical key and normalised value for a write, or why it is refused.
    pub fn validate(key: &str, value: &str) -> Result<(&'static str, String), SettingError> {
        let (canon, _, kind) = SCHEMA
            .iter()
            .find(|(canon, aliases, _)| *canon == key || aliases.contains(&key))
            .ok_or_else(|| SettingError::UnknownKey(key.to_string()))?;
        let v = value.trim();
        let invalid = || SettingError::InvalidValue {
            key: canon,
            value: value.to_string(),
        };
        let normalised = match kind {
            SettingKind::UInt { min, max } => {
                let n: u64 = v.parse().map_err(|_| invalid())?;
                if n < *min || n > *max {
                    return Err(invalid());
                }
                n.to_string()
            }
            SettingKind::Bool => match v.to_ascii_lowercase().as_str() {
                "true" | "1" => "true".to_string(),
                "false" | "0" => "false".to_string(),
                _ => return Err(invalid()),
            },
            SettingKind::FileExistsPolicy => match v.to_ascii_lowercase().as_str() {
                p @ ("rename" | "overwrite" | "ask") => p.to_string(),
                _ => return Err(invalid()),
            },
            SettingKind::Text => value.to_string(),
        };
        Ok((canon, normalised))
    }

    /// Maps a known key (canonical or alias) to its default string representation.
    pub fn default_for_key(key: &str) -> Option<String> {
        let def = Self::default();
        let v = match Self::canonical_key(key)? {
            "connection.max_connections_per_download" => {
                def.max_connections_per_download.to_string()
            }
            "connection.max_connections_per_server" => def.max_connections_per_server.to_string(),
            "connection.global_speed_limit_kbps" => def.global_speed_limit_kbps.to_string(),
            "downloads.duplicate_policy" => def.file_exists_policy,
            "downloads.default_directory" => def.default_download_directory,
            "downloads.temporary_directory" => def.temporary_directory,
            "downloads.open_file_on_complete" => def.open_file_on_complete.to_string(),
            "downloads.open_folder_on_complete" => def.open_folder_on_complete.to_string(),
            "general.monitor_clipboard" => def.monitor_clipboard.to_string(),
            "general.show_file_info_dialog" => def.show_file_info_dialog.to_string(),
            "general.start_on_login" => def.start_on_login.to_string(),
            "antivirus.enabled" => def.antivirus_enabled.to_string(),
            "antivirus.command" => def.antivirus_command,
            "antivirus.args" => def.antivirus_args,
            _ => return None,
        };
        Some(v)
    }

    /// Builds the typed view from a key lookup (canonical keys), using defaults for unset or
    /// unparsable values.
    pub fn from_lookup<E>(
        mut get: impl FnMut(&str) -> Result<Option<String>, E>,
    ) -> Result<Self, E> {
        let def = Self::default();
        let mut num = |k: &str, d: u64| -> Result<u64, E> {
            Ok(get(k)?.and_then(|s| s.trim().parse().ok()).unwrap_or(d))
        };
        let max_conn_dl = num(
            "connection.max_connections_per_download",
            def.max_connections_per_download as u64,
        )?;
        let max_conn_srv = num(
            "connection.max_connections_per_server",
            def.max_connections_per_server as u64,
        )?;
        let speed = num(
            "connection.global_speed_limit_kbps",
            def.global_speed_limit_kbps,
        )?;
        let mut flag = |k: &str, d: bool| -> Result<bool, E> {
            Ok(get(k)?.and_then(|s| s.trim().parse().ok()).unwrap_or(d))
        };
        let open_file = flag("downloads.open_file_on_complete", def.open_file_on_complete)?;
        let open_folder = flag(
            "downloads.open_folder_on_complete",
            def.open_folder_on_complete,
        )?;
        let clip = flag("general.monitor_clipboard", def.monitor_clipboard)?;
        let info = flag("general.show_file_info_dialog", def.show_file_info_dialog)?;
        let login = flag("general.start_on_login", def.start_on_login)?;
        let av = flag("antivirus.enabled", def.antivirus_enabled)?;
        Ok(Self {
            max_connections_per_download: max_conn_dl as u32,
            max_connections_per_server: max_conn_srv as u32,
            global_speed_limit_kbps: speed,
            file_exists_policy: get("downloads.duplicate_policy")?
                .unwrap_or(def.file_exists_policy),
            default_download_directory: get("downloads.default_directory")?
                .unwrap_or(def.default_download_directory),
            temporary_directory: get("downloads.temporary_directory")?
                .unwrap_or(def.temporary_directory),
            open_file_on_complete: open_file,
            open_folder_on_complete: open_folder,
            monitor_clipboard: clip,
            show_file_info_dialog: info,
            start_on_login: login,
            antivirus_enabled: av,
            antivirus_command: get("antivirus.command")?.unwrap_or(def.antivirus_command),
            antivirus_args: get("antivirus.args")?.unwrap_or(def.antivirus_args),
        })
    }

    /// `(canonical key, value)` pairs for persisting every field.
    pub fn to_pairs(&self) -> Vec<(&'static str, String)> {
        vec![
            (
                "connection.max_connections_per_download",
                self.max_connections_per_download.to_string(),
            ),
            (
                "connection.max_connections_per_server",
                self.max_connections_per_server.to_string(),
            ),
            (
                "connection.global_speed_limit_kbps",
                self.global_speed_limit_kbps.to_string(),
            ),
            (
                "downloads.duplicate_policy",
                self.file_exists_policy.clone(),
            ),
            (
                "downloads.default_directory",
                self.default_download_directory.clone(),
            ),
            (
                "downloads.temporary_directory",
                self.temporary_directory.clone(),
            ),
            (
                "downloads.open_file_on_complete",
                self.open_file_on_complete.to_string(),
            ),
            (
                "downloads.open_folder_on_complete",
                self.open_folder_on_complete.to_string(),
            ),
            (
                "general.monitor_clipboard",
                self.monitor_clipboard.to_string(),
            ),
            (
                "general.show_file_info_dialog",
                self.show_file_info_dialog.to_string(),
            ),
            ("general.start_on_login", self.start_on_login.to_string()),
            ("antivirus.enabled", self.antivirus_enabled.to_string()),
            ("antivirus.command", self.antivirus_command.clone()),
            ("antivirus.args", self.antivirus_args.clone()),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aliases_normalise_to_one_key_and_values_are_typed() {
        assert_eq!(
            TypedSettings::validate("speed_limit", " 512 ").unwrap(),
            ("connection.global_speed_limit_kbps", "512".to_string())
        );
        assert_eq!(
            TypedSettings::validate("duplicate_policy", "Overwrite").unwrap(),
            ("downloads.duplicate_policy", "overwrite".to_string())
        );
        assert!(TypedSettings::validate("speed_limit", "fast").is_err());
        assert!(TypedSettings::validate("connection.max_connections_per_server", "0").is_err());
        assert!(TypedSettings::validate("antivirus.enabled", "yes please").is_err());
        assert!(TypedSettings::validate("downloads.duplicate_policy", "skip").is_err());
        assert!(matches!(
            TypedSettings::validate("no.such.key", "1"),
            Err(SettingError::UnknownKey(_))
        ));
    }

    #[test]
    fn every_schema_key_has_a_default_and_round_trips() {
        let def = TypedSettings::default();
        for (canon, aliases, _) in SCHEMA {
            assert!(TypedSettings::default_for_key(canon).is_some(), "{canon}");
            for a in *aliases {
                assert_eq!(TypedSettings::canonical_key(a), Some(*canon));
            }
        }
        let pairs = def.to_pairs();
        assert_eq!(pairs.len(), SCHEMA.len());
        let back = TypedSettings::from_lookup::<()>(|k| {
            Ok(pairs.iter().find(|(c, _)| *c == k).map(|(_, v)| v.clone()))
        })
        .unwrap();
        assert_eq!(back, def);
    }
}
