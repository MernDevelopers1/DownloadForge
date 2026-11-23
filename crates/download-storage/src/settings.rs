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
    /// One of `dark`, `light`.
    Theme,
    Text,
    /// One of the listed values (lower case).
    OneOf(&'static [&'static str]),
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
        "connection.timeout_seconds",
        &["timeout_seconds"],
        SettingKind::UInt { min: 1, max: 3600 },
    ),
    (
        "connection.max_retries",
        &["max_retries"],
        SettingKind::UInt { min: 0, max: 100 },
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
    (
        "downloads.start_immediately",
        &["start_immediately"],
        SettingKind::Bool,
    ),
    (
        "downloads.show_complete_dialog",
        &["show_complete_dialog"],
        SettingKind::Bool,
    ),
    ("downloads.open_file_on_complete", &[], SettingKind::Bool),
    ("downloads.open_folder_on_complete", &[], SettingKind::Bool),
    (
        "general.browser_integration",
        &["browser_integration"],
        SettingKind::Bool,
    ),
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
        "file_types.monitored_extensions",
        &["monitored_extensions"],
        SettingKind::Text,
    ),
    (
        "file_types.min_size_bytes",
        &["min_file_size_bytes"],
        SettingKind::UInt {
            min: 0,
            max: u64::MAX,
        },
    ),
    (
        "file_types.excluded_sites",
        &["excluded_sites"],
        SettingKind::Text,
    ),
    ("paths.category.compressed", &[], SettingKind::Text),
    ("paths.category.documents", &[], SettingKind::Text),
    ("paths.category.music", &[], SettingKind::Text),
    ("paths.category.programs", &[], SettingKind::Text),
    ("paths.category.video", &[], SettingKind::Text),
    ("paths.remember_category_folder", &[], SettingKind::Bool),
    (
        "categories.custom",
        &["custom_categories"],
        SettingKind::Text,
    ),
    ("sounds.enabled", &["sounds_enabled"], SettingKind::Bool),
    ("sounds.complete", &["sound_complete"], SettingKind::Text),
    ("sounds.error", &["sound_error"], SettingKind::Text),
    (
        "sounds.queue_finished",
        &["sound_queue_finished"],
        SettingKind::Text,
    ),
    ("appearance.theme", &["theme"], SettingKind::Theme),
    ("appearance.language", &["language"], SettingKind::Text),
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
    // P7-4 proxy. The password is a secret and lives in the OS keyring, not here (P7-5).
    (
        "proxy.mode",
        &["proxy_mode"],
        SettingKind::OneOf(&["direct", "system", "manual"]),
    ),
    (
        "proxy.type",
        &["proxy_type"],
        SettingKind::OneOf(&["http", "https", "socks5"]),
    ),
    ("proxy.host", &["proxy_host"], SettingKind::Text),
    (
        "proxy.port",
        &["proxy_port"],
        SettingKind::UInt { min: 1, max: 65535 },
    ),
    ("proxy.username", &["proxy_username"], SettingKind::Text),
    ("proxy.bypass", &["proxy_bypass"], SettingKind::Text),
    // P7-6: yt-dlp to use; empty means `yt-dlp` on PATH.
    ("ytdlp.path", &["ytdlp_path"], SettingKind::Text),
    // P7-10 (torrent builds): find peers through the DHT (needed by most magnet links).
    ("torrent.dht", &["torrent_dht"], SettingKind::Bool),
    // When YouTube refuses the browser's SABR stream, continue the job through yt-dlp (if found).
    ("ytdlp.youtube_fallback", &[], SettingKind::Bool),
    // P12F-2: Instagram API base URL (empty means https://www.instagram.com).
    ("instagram.api_base", &[], SettingKind::Text),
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
    pub timeout_seconds: u32,
    pub max_retries: u32,
    pub file_exists_policy: String, // "rename", "overwrite", "ask"
    pub default_download_directory: String,
    pub temporary_directory: String,
    pub start_immediately: bool,
    pub show_complete_dialog: bool,
    pub open_file_on_complete: bool,
    pub open_folder_on_complete: bool,
    pub browser_integration: bool,
    pub monitor_clipboard: bool,
    pub show_file_info_dialog: bool,
    pub start_on_login: bool,
    pub monitored_extensions: String,
    pub min_file_size_bytes: u64,
    pub excluded_sites: String,
    pub category_compressed_path: String,
    pub category_documents_path: String,
    pub category_music_path: String,
    pub category_programs_path: String,
    pub category_video_path: String,
    pub remember_category_folder: bool,
    pub custom_categories: String,
    pub sounds_enabled: bool,
    pub sound_complete: String,
    pub sound_error: String,
    pub sound_queue_finished: String,
    pub theme: String,
    pub language: String,
    pub antivirus_enabled: bool,
    pub antivirus_command: String,
    pub antivirus_args: String,
    pub proxy_mode: String,
    pub proxy_type: String,
    pub proxy_host: String,
    pub proxy_port: u32,
    pub proxy_username: String,
    pub proxy_bypass: String,
    pub ytdlp_path: String,
    pub torrent_dht: bool,
    pub ytdlp_youtube_fallback: bool,
    pub instagram_api_base: String,
}

impl Default for TypedSettings {
    fn default() -> Self {
        Self {
            max_connections_per_download: 8,
            max_connections_per_server: 4,
            global_speed_limit_kbps: 0,
            timeout_seconds: 30,
            max_retries: 8,
            file_exists_policy: "rename".to_string(),
            default_download_directory: String::new(),
            temporary_directory: String::new(),
            start_immediately: false,
            show_complete_dialog: true,
            open_file_on_complete: false,
            open_folder_on_complete: false,
            browser_integration: true,
            monitor_clipboard: true,
            show_file_info_dialog: true,
            start_on_login: false,
            monitored_extensions: "3GP 7Z AAC ACE AIF ARJ ASF AVI BIN BZ2 EXE GZ GZIP IMG ISO LZH M4A M4V MKV MOV MP3 MP4 MPA MPE MPEG MPG MSI MSU OGG OGV PDF PLJ PPS PPT PPTX QT R0* R1* RA RAR RM RMVB SEA SIT SITX TAR TIF TIFF TS WAV WMA WMV Z ZIP".to_string(),
            min_file_size_bytes: 0,
            excluded_sites: String::new(),
            category_compressed_path: String::new(),
            category_documents_path: String::new(),
            category_music_path: String::new(),
            category_programs_path: String::new(),
            category_video_path: String::new(),
            remember_category_folder: true,
            custom_categories: "[]".to_string(),
            sounds_enabled: true,
            sound_complete: String::new(),
            sound_error: String::new(),
            sound_queue_finished: String::new(),
            theme: "dark".to_string(),
            language: "en".to_string(),
            antivirus_enabled: false,
            antivirus_command: String::new(),
            antivirus_args: String::new(),
            // reqwest's default: the proxy from the environment, if any.
            proxy_mode: "system".to_string(),
            proxy_type: "http".to_string(),
            proxy_host: String::new(),
            proxy_port: 8080,
            proxy_username: String::new(),
            proxy_bypass: String::new(),
            ytdlp_path: String::new(),
            torrent_dht: true,
            ytdlp_youtube_fallback: true,
            instagram_api_base: String::new(),
        }
    }
}

/// A proxy host as `proxy.rs` uses it: a DNS name, IPv4, or IPv6 (bare or in brackets). No
/// scheme, port, path or user (they have their own settings), so what is saved is what runs.
fn is_valid_proxy_host(v: &str) -> bool {
    let inner = v
        .strip_prefix('[')
        .and_then(|x| x.strip_suffix(']'))
        .unwrap_or(v);
    if inner.parse::<std::net::IpAddr>().is_ok() {
        return true;
    }
    if v.starts_with('[') || inner.len() > 253 {
        return false;
    }
    let name = inner.strip_suffix('.').unwrap_or(inner);
    !name.is_empty()
        && name.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        })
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
            SettingKind::Theme => match v.to_ascii_lowercase().as_str() {
                t @ ("dark" | "light" | "system") => t.to_string(),
                _ => return Err(invalid()),
            },
            SettingKind::Text => {
                if *canon == "proxy.host" && !v.is_empty() && !is_valid_proxy_host(v) {
                    return Err(invalid());
                }
                value.to_string()
            }
            SettingKind::OneOf(options) => {
                let v = v.to_ascii_lowercase();
                if !options.contains(&v.as_str()) {
                    return Err(invalid());
                }
                v
            }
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
            "connection.timeout_seconds" => def.timeout_seconds.to_string(),
            "connection.max_retries" => def.max_retries.to_string(),
            "downloads.duplicate_policy" => def.file_exists_policy,
            "downloads.default_directory" => def.default_download_directory,
            "downloads.temporary_directory" => def.temporary_directory,
            "downloads.start_immediately" => def.start_immediately.to_string(),
            "downloads.show_complete_dialog" => def.show_complete_dialog.to_string(),
            "downloads.open_file_on_complete" => def.open_file_on_complete.to_string(),
            "downloads.open_folder_on_complete" => def.open_folder_on_complete.to_string(),
            "general.browser_integration" => def.browser_integration.to_string(),
            "general.monitor_clipboard" => def.monitor_clipboard.to_string(),
            "general.show_file_info_dialog" => def.show_file_info_dialog.to_string(),
            "general.start_on_login" => def.start_on_login.to_string(),
            "file_types.monitored_extensions" => def.monitored_extensions,
            "file_types.min_size_bytes" => def.min_file_size_bytes.to_string(),
            "file_types.excluded_sites" => def.excluded_sites,
            "paths.category.compressed" => def.category_compressed_path,
            "paths.category.documents" => def.category_documents_path,
            "paths.category.music" => def.category_music_path,
            "paths.category.programs" => def.category_programs_path,
            "paths.category.video" => def.category_video_path,
            "paths.remember_category_folder" => def.remember_category_folder.to_string(),
            "categories.custom" => def.custom_categories,
            "sounds.enabled" => def.sounds_enabled.to_string(),
            "sounds.complete" => def.sound_complete,
            "sounds.error" => def.sound_error,
            "sounds.queue_finished" => def.sound_queue_finished,
            "appearance.theme" => def.theme,
            "appearance.language" => def.language,
            "antivirus.enabled" => def.antivirus_enabled.to_string(),
            "antivirus.command" => def.antivirus_command,
            "antivirus.args" => def.antivirus_args,
            "proxy.mode" => def.proxy_mode,
            "proxy.type" => def.proxy_type,
            "proxy.host" => def.proxy_host,
            "proxy.port" => def.proxy_port.to_string(),
            "proxy.username" => def.proxy_username,
            "proxy.bypass" => def.proxy_bypass,
            "ytdlp.path" => def.ytdlp_path,
            "torrent.dht" => def.torrent_dht.to_string(),
            "ytdlp.youtube_fallback" => def.ytdlp_youtube_fallback.to_string(),
            "instagram.api_base" => def.instagram_api_base,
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
        let timeout = num("connection.timeout_seconds", def.timeout_seconds as u64)?;
        let retries = num("connection.max_retries", def.max_retries as u64)?;
        let min_size = num("file_types.min_size_bytes", def.min_file_size_bytes)?;
        let proxy_port = num("proxy.port", def.proxy_port as u64)?;
        let mut flag = |k: &str, d: bool| -> Result<bool, E> {
            Ok(get(k)?.and_then(|s| s.trim().parse().ok()).unwrap_or(d))
        };
        let open_file = flag("downloads.open_file_on_complete", def.open_file_on_complete)?;
        let open_folder = flag(
            "downloads.open_folder_on_complete",
            def.open_folder_on_complete,
        )?;
        let start_imm = flag("downloads.start_immediately", def.start_immediately)?;
        let show_comp = flag("downloads.show_complete_dialog", def.show_complete_dialog)?;
        let browser_int = flag("general.browser_integration", def.browser_integration)?;
        let clip = flag("general.monitor_clipboard", def.monitor_clipboard)?;
        let info = flag("general.show_file_info_dialog", def.show_file_info_dialog)?;
        let login = flag("general.start_on_login", def.start_on_login)?;
        let rem_cat = flag(
            "paths.remember_category_folder",
            def.remember_category_folder,
        )?;
        let snd_on = flag("sounds.enabled", def.sounds_enabled)?;
        let av = flag("antivirus.enabled", def.antivirus_enabled)?;
        let dht = flag("torrent.dht", def.torrent_dht)?;
        let yt_fallback = flag("ytdlp.youtube_fallback", def.ytdlp_youtube_fallback)?;
        let mut text = |k: &str, d: String| -> Result<String, E> { Ok(get(k)?.unwrap_or(d)) };
        Ok(Self {
            max_connections_per_download: max_conn_dl as u32,
            max_connections_per_server: max_conn_srv as u32,
            global_speed_limit_kbps: speed,
            timeout_seconds: timeout as u32,
            max_retries: retries as u32,
            file_exists_policy: text("downloads.duplicate_policy", def.file_exists_policy)?,
            default_download_directory: text(
                "downloads.default_directory",
                def.default_download_directory,
            )?,
            temporary_directory: text("downloads.temporary_directory", def.temporary_directory)?,
            start_immediately: start_imm,
            show_complete_dialog: show_comp,
            open_file_on_complete: open_file,
            open_folder_on_complete: open_folder,
            browser_integration: browser_int,
            monitor_clipboard: clip,
            show_file_info_dialog: info,
            start_on_login: login,
            monitored_extensions: text(
                "file_types.monitored_extensions",
                def.monitored_extensions,
            )?,
            min_file_size_bytes: min_size,
            excluded_sites: text("file_types.excluded_sites", def.excluded_sites)?,
            category_compressed_path: text(
                "paths.category.compressed",
                def.category_compressed_path,
            )?,
            category_documents_path: text("paths.category.documents", def.category_documents_path)?,
            category_music_path: text("paths.category.music", def.category_music_path)?,
            category_programs_path: text("paths.category.programs", def.category_programs_path)?,
            category_video_path: text("paths.category.video", def.category_video_path)?,
            remember_category_folder: rem_cat,
            custom_categories: text("categories.custom", def.custom_categories)?,
            sounds_enabled: snd_on,
            sound_complete: text("sounds.complete", def.sound_complete)?,
            sound_error: text("sounds.error", def.sound_error)?,
            sound_queue_finished: text("sounds.queue_finished", def.sound_queue_finished)?,
            theme: text("appearance.theme", def.theme)?,
            language: text("appearance.language", def.language)?,
            antivirus_enabled: av,
            antivirus_command: text("antivirus.command", def.antivirus_command)?,
            antivirus_args: text("antivirus.args", def.antivirus_args)?,
            proxy_mode: text("proxy.mode", def.proxy_mode)?,
            proxy_type: text("proxy.type", def.proxy_type)?,
            proxy_host: text("proxy.host", def.proxy_host)?,
            proxy_port: proxy_port.min(65535) as u32,
            proxy_username: text("proxy.username", def.proxy_username)?,
            proxy_bypass: text("proxy.bypass", def.proxy_bypass)?,
            ytdlp_path: text("ytdlp.path", def.ytdlp_path)?,
            torrent_dht: dht,
            ytdlp_youtube_fallback: yt_fallback,
            instagram_api_base: text("instagram.api_base", def.instagram_api_base)?,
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
                "connection.timeout_seconds",
                self.timeout_seconds.to_string(),
            ),
            ("connection.max_retries", self.max_retries.to_string()),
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
                "downloads.start_immediately",
                self.start_immediately.to_string(),
            ),
            (
                "downloads.show_complete_dialog",
                self.show_complete_dialog.to_string(),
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
                "general.browser_integration",
                self.browser_integration.to_string(),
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
            (
                "file_types.monitored_extensions",
                self.monitored_extensions.clone(),
            ),
            (
                "file_types.min_size_bytes",
                self.min_file_size_bytes.to_string(),
            ),
            ("file_types.excluded_sites", self.excluded_sites.clone()),
            (
                "paths.category.compressed",
                self.category_compressed_path.clone(),
            ),
            (
                "paths.category.documents",
                self.category_documents_path.clone(),
            ),
            ("paths.category.music", self.category_music_path.clone()),
            (
                "paths.category.programs",
                self.category_programs_path.clone(),
            ),
            ("paths.category.video", self.category_video_path.clone()),
            (
                "paths.remember_category_folder",
                self.remember_category_folder.to_string(),
            ),
            ("categories.custom", self.custom_categories.clone()),
            ("sounds.enabled", self.sounds_enabled.to_string()),
            ("sounds.complete", self.sound_complete.clone()),
            ("sounds.error", self.sound_error.clone()),
            ("sounds.queue_finished", self.sound_queue_finished.clone()),
            ("appearance.theme", self.theme.clone()),
            ("appearance.language", self.language.clone()),
            ("antivirus.enabled", self.antivirus_enabled.to_string()),
            ("antivirus.command", self.antivirus_command.clone()),
            ("antivirus.args", self.antivirus_args.clone()),
            ("proxy.mode", self.proxy_mode.clone()),
            ("proxy.type", self.proxy_type.clone()),
            ("proxy.host", self.proxy_host.clone()),
            ("proxy.port", self.proxy_port.to_string()),
            ("proxy.username", self.proxy_username.clone()),
            ("proxy.bypass", self.proxy_bypass.clone()),
            ("ytdlp.path", self.ytdlp_path.clone()),
            ("torrent.dht", self.torrent_dht.to_string()),
            (
                "ytdlp.youtube_fallback",
                self.ytdlp_youtube_fallback.to_string(),
            ),
            ("instagram.api_base", self.instagram_api_base.clone()),
        ]
    }
}

#[cfg(test)]
mod tests {
    /// Phase 9 review: IPv6 hosts were refused and `bad host!` / `a..b` were saved, then failed
    /// only at run time.
    #[test]
    fn proxy_host_accepts_names_and_ip_addresses_only() {
        for ok in [
            "proxy.corp.internal",
            "10.0.0.5",
            "::1",
            "[2001:db8::1]",
            "fe80::1",
            "my_proxy",
            "proxy.example.com.",
        ] {
            assert!(
                super::TypedSettings::validate("proxy.host", ok).is_ok(),
                "{ok} must be accepted"
            );
        }
        for bad in [
            "bad host!",
            "a..b",
            "-lead.example",
            "http://proxy:8080/x",
            "proxy:8080",
            "user@proxy",
            "[not-an-ip]",
            "proxy?x",
        ] {
            assert!(
                super::TypedSettings::validate("proxy.host", bad).is_err(),
                "{bad} must be refused"
            );
        }
    }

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
