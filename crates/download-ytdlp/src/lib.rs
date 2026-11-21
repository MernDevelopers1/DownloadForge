//! yt-dlp as an optional external **resolver** (P7-6, ADR-0004): it turns a page URL into direct
//! media URLs and their HTTP headers; DownloadForge's engine downloads the bytes.
//!
//! - Never bundled or downloaded: found on `PATH` or at a configured path.
//! - Extraction only (`--dump-single-json`); no shell; `--` before the URL so a URL can never
//!   be read as an option.
//! - Bounded by a timeout; the process is killed on timeout or when the caller gives up.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Deserialize;
use thiserror::Error;
use tokio::process::Command;

pub mod instagram;

#[derive(Debug, Error)]
pub enum YtdlpError {
    #[error(
        "yt-dlp is not installed (install it from your package manager or set its path in Options)"
    )]
    NotInstalled,
    #[error("yt-dlp took longer than {0} s")]
    Timeout(u64),
    #[error("yt-dlp could not extract this page: {0}")]
    Failed(String),
    #[error("yt-dlp output not understood: {0}")]
    BadOutput(String),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

/// One direct media URL with the headers yt-dlp says it needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Track {
    pub url: String,
    pub headers: HashMap<String, String>,
    pub ext: String,
    pub filesize: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolved {
    pub title: String,
    /// Extension of the final file (`mp4`, `webm`, ...).
    pub ext: String,
    /// Single file (muxed or audio-only), or the video track when `audio` is set.
    pub video: Track,
    /// Separate audio track: video and audio are downloaded in parallel and muxed.
    pub audio: Option<Track>,
}

/// One entry in a playlist.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PlaylistEntry {
    pub id: String,
    pub title: String,
    pub url: String,
    pub duration: Option<f64>,
    /// If unavailable (e.g. private, deleted, geo-blocked), reason why. None if available.
    pub unavailable_reason: Option<String>,
}

/// A parsed playlist or multi-video page.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Playlist {
    pub id: String,
    pub title: String,
    pub entries: Vec<PlaylistEntry>,
    pub webpage_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum QualityError {
    #[error("{0}")]
    NoFormatMatching(String),
}

/// Evaluates a target max height (e.g. 720) against available heights.
/// Returns the highest available height <= max_height, or an error if none match.
pub fn select_quality_height(
    available_heights: &[u32],
    max_height: u32,
) -> Result<u32, QualityError> {
    let mut best: Option<u32> = None;
    for &h in available_heights {
        if h <= max_height {
            if let Some(curr) = best {
                if h > curr {
                    best = Some(h);
                }
            } else {
                best = Some(h);
            }
        }
    }
    best.ok_or_else(|| {
        QualityError::NoFormatMatching(format!("Skipped: no format \u{2264} {max_height}p"))
    })
}

/// Constructs a yt-dlp format selector for a given quality rule (e.g. "720p", "audio_m4a").
pub fn format_selector_for_quality_rule(rule: &str) -> String {
    let trimmed = rule.trim();
    if let Some(stripped) = trimmed.strip_suffix('p') {
        if let Ok(h) = stripped.parse::<u32>() {
            return format!("bestvideo[height<={h}][vcodec^=avc1]+bestaudio[acodec^=mp4a]/bestvideo[height<={h}]+bestaudio/best[height<={h}]");
        }
    }
    if trimmed.eq_ignore_ascii_case("audio_m4a") || trimmed.eq_ignore_ascii_case("m4a") {
        return "bestaudio[ext=m4a]/bestaudio/ba".into();
    }
    if trimmed.eq_ignore_ascii_case("audio_mp3") || trimmed.eq_ignore_ascii_case("mp3") {
        return "bestaudio/ba".into();
    }
    if trimmed.is_empty() {
        "bv*+ba/b".into()
    } else {
        trimmed.to_string()
    }
}

#[derive(Deserialize)]
struct RawFormat {
    url: Option<String>,
    #[serde(default)]
    http_headers: HashMap<String, String>,
    ext: Option<String>,
    vcodec: Option<String>,
    acodec: Option<String>,
    filesize: Option<u64>,
    filesize_approx: Option<u64>,
}

#[derive(Deserialize)]
struct RawInfo {
    title: Option<String>,
    ext: Option<String>,
    url: Option<String>,
    #[serde(default)]
    http_headers: HashMap<String, String>,
    filesize: Option<u64>,
    filesize_approx: Option<u64>,
    requested_formats: Option<Vec<RawFormat>>,
    #[serde(rename = "_type")]
    kind: Option<String>,
    #[serde(default)]
    entries: Option<Vec<serde_json::Value>>,
}

/// Parses `yt-dlp --dump-single-json` output.
pub fn parse(json: &str) -> Result<Resolved, YtdlpError> {
    let info: RawInfo =
        serde_json::from_str(json).map_err(|e| YtdlpError::BadOutput(e.to_string()))?;
    if (info.kind.as_deref() == Some("playlist") || info.entries.is_some())
        && info.url.is_none()
        && info.requested_formats.is_none()
    {
        return Err(YtdlpError::Failed(
            "This link has several items (a playlist or a multi-video post): use the playlist download to choose them."
                .into(),
        ));
    }
    let title = info.title.unwrap_or_else(|| "video".into());
    let ext = info.ext.clone().unwrap_or_else(|| "mp4".into());
    let track = |f: RawFormat| -> Option<Track> {
        let url = f.url?;
        if !(url.starts_with("http://") || url.starts_with("https://")) {
            return None; // manifests on other schemes are not handed to the HTTP engine
        }
        Some(Track {
            url,
            headers: f.http_headers,
            ext: f.ext.unwrap_or_default(),
            filesize: f.filesize.or(f.filesize_approx),
        })
    };
    if let Some(formats) = info.requested_formats.filter(|f| f.len() == 2) {
        let (mut v, mut a) = (None, None);
        for f in formats {
            let video_less = f.vcodec.as_deref() == Some("none");
            let audio_less = f.acodec.as_deref() == Some("none");
            match (video_less, audio_less) {
                (true, _) => a = track(f),
                (_, true) => v = track(f),
                _ => v = v.or_else(|| track(f)),
            }
        }
        return match (v, a) {
            (Some(video), Some(audio)) => Ok(Resolved {
                title,
                ext,
                video,
                audio: Some(audio),
            }),
            _ => Err(YtdlpError::BadOutput(
                "requested formats without usable URLs".into(),
            )),
        };
    }
    let video = track(RawFormat {
        url: info.url,
        http_headers: info.http_headers,
        ext: Some(ext.clone()),
        vcodec: None,
        acodec: None,
        filesize: info.filesize,
        filesize_approx: info.filesize_approx,
    })
    .ok_or_else(|| YtdlpError::BadOutput("no direct http(s) URL in the output".into()))?;
    Ok(Resolved {
        title,
        ext,
        video,
        audio: None,
    })
}

fn collect_entries(
    val: &serde_json::Value,
    out: &mut Vec<PlaylistEntry>,
    max_entries: usize,
) -> Result<(), YtdlpError> {
    if let Some(entries_arr) = val.get("entries").and_then(|e| e.as_array()) {
        if out.len() + entries_arr.len() > max_entries {
            return Err(YtdlpError::Failed(format!(
                "playlist exceeds limit of {max_entries} entries"
            )));
        }
        for item in entries_arr {
            let kind = item.get("_type").and_then(|k| k.as_str()).unwrap_or("");
            if kind == "playlist" || item.get("entries").and_then(|e| e.as_array()).is_some() {
                collect_entries(item, out, max_entries)?;
            } else {
                if out.len() >= max_entries {
                    return Err(YtdlpError::Failed(format!(
                        "playlist exceeds limit of {max_entries} entries"
                    )));
                }
                let id = item
                    .get("id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let title = item
                    .get("title")
                    .and_then(|v| v.as_str())
                    .unwrap_or("video")
                    .to_string();
                let url_str = item
                    .get("url")
                    .and_then(|v| v.as_str())
                    .or_else(|| item.get("webpage_url").and_then(|v| v.as_str()))
                    .unwrap_or("");
                let full_url = if url_str.starts_with("http://") || url_str.starts_with("https://")
                {
                    url_str.to_string()
                } else if !id.is_empty() {
                    format!("https://www.youtube.com/watch?v={id}")
                } else {
                    url_str.to_string()
                };
                let duration = item.get("duration").and_then(|v| v.as_f64());

                let mut unavailable = None;
                if let Some(avail) = item.get("availability").and_then(|v| v.as_str()) {
                    if avail == "private" || avail == "needs_auth" || avail == "subscriber_only" {
                        unavailable = Some(avail.to_string());
                    }
                }
                if unavailable.is_none() {
                    let lower = title.to_lowercase();
                    if (lower.starts_with('[') && lower.ends_with(']'))
                        && (lower.contains("private")
                            || lower.contains("deleted")
                            || lower.contains("unavailable"))
                    {
                        unavailable =
                            Some(title.trim_matches(|c| c == '[' || c == ']').to_string());
                    }
                }

                out.push(PlaylistEntry {
                    id,
                    title,
                    url: full_url,
                    duration,
                    unavailable_reason: unavailable,
                });
            }
        }
    }
    Ok(())
}

/// Parses `yt-dlp --flat-playlist --dump-single-json` output.
/// Refuses playlists with more than `max_entries` (default: 5,000) and never allocates before the bound.
pub fn parse_playlist(json: &str, max_entries: usize) -> Result<Playlist, YtdlpError> {
    let val: serde_json::Value =
        serde_json::from_str(json).map_err(|e| YtdlpError::BadOutput(e.to_string()))?;
    let id = val
        .get("id")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let title = val
        .get("title")
        .and_then(|v| v.as_str())
        .unwrap_or("playlist")
        .to_string();
    let webpage_url = val
        .get("webpage_url")
        .and_then(|v| v.as_str())
        .map(str::to_string);
    let mut entries = Vec::new();
    collect_entries(&val, &mut entries, max_entries)?;
    Ok(Playlist {
        id,
        title,
        entries,
        webpage_url,
    })
}

fn runnable(p: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        p.metadata()
            .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
    }
    #[cfg(not(unix))]
    {
        p.is_file()
    }
}

/// The yt-dlp to run: the configured path if it is a runnable file, else the copy bundled next to
/// the running program (the Windows installer ships one), else `yt-dlp` on `PATH`.
pub fn find(configured: Option<&Path>) -> Option<PathBuf> {
    let app_dir = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf));
    find_in(
        configured,
        app_dir.as_deref(),
        std::env::var_os("PATH").as_deref(),
    )
}

/// [`find`] with its inputs explicit: `app_dir` is the folder of the running program and `path`
/// the `PATH` value.
pub fn find_in(
    configured: Option<&Path>,
    app_dir: Option<&Path>,
    path: Option<&std::ffi::OsStr>,
) -> Option<PathBuf> {
    if let Some(p) = configured.filter(|p| !p.as_os_str().is_empty()) {
        return runnable(p).then(|| p.to_path_buf());
    }
    let exe = if cfg!(windows) {
        "yt-dlp.exe"
    } else {
        "yt-dlp"
    };
    if let Some(bundled) = app_dir.map(|d| d.join(exe)).filter(|p| runnable(p)) {
        return Some(bundled);
    }
    path.and_then(|paths| {
        std::env::split_paths(paths)
            .map(|d| d.join(exe))
            .find(|p| runnable(p))
    })
}

/// `yt-dlp --version`.
pub async fn version(bin: &Path) -> Result<String, YtdlpError> {
    let out = tokio::time::timeout(
        Duration::from_secs(15),
        Command::new(bin)
            .arg("--version")
            .kill_on_drop(true)
            .output(),
    )
    .await
    .map_err(|_| YtdlpError::Timeout(15))??;
    if !out.status.success() {
        return Err(YtdlpError::Failed(
            String::from_utf8_lossy(&out.stderr).trim().to_string(),
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// Resolves a page URL. `format` is a yt-dlp format selector (default: best video + best audio,
/// or the best single file).
pub async fn resolve(
    bin: &Path,
    page_url: &str,
    format: Option<&str>,
    timeout: Duration,
) -> Result<Resolved, YtdlpError> {
    resolve_with_proxy(bin, page_url, format, None, timeout).await
}

/// Resolves a page URL with an optional proxy URL (e.g. `http://proxy:8080`, `socks5://...`).
pub async fn resolve_with_proxy(
    bin: &Path,
    page_url: &str,
    format: Option<&str>,
    proxy: Option<&str>,
    timeout: Duration,
) -> Result<Resolved, YtdlpError> {
    if !(page_url.starts_with("http://") || page_url.starts_with("https://")) {
        return Err(YtdlpError::Failed(
            "only http(s) pages can be resolved".into(),
        ));
    }
    let mut cmd = Command::new(bin);
    cmd.args([
        "--ignore-config",
        "--dump-single-json",
        "--no-playlist",
        "--no-warnings",
        "--no-progress",
        "-f",
        format.unwrap_or("bv*+ba/b"),
    ]);
    // A proxy with a login goes in a private config file: argv is world-readable through
    // /proc/<pid>/cmdline. The file is removed when `_secret_cfg` drops (after the run).
    let mut _secret_cfg = None;
    if let Some(p) = proxy.filter(|p| !p.trim().is_empty()) {
        if p.contains('@') {
            let cfg = PrivateConfig::write(&format!("--proxy {p}\n"))?;
            cmd.arg("--config-locations").arg(&cfg.0);
            _secret_cfg = Some(cfg);
        } else {
            cmd.args(["--proxy", p]);
        }
    }
    cmd.args(["--", page_url])
        .stdin(std::process::Stdio::null())
        .kill_on_drop(true);
    let out = tokio::time::timeout(timeout, cmd.output())
        .await
        .map_err(|_| YtdlpError::Timeout(timeout.as_secs()))??;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        let line = err
            .lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("unknown error");
        return Err(YtdlpError::Failed(line.trim().chars().take(300).collect()));
    }
    parse(&String::from_utf8_lossy(&out.stdout))
}

/// Resolves a playlist URL with `--flat-playlist --dump-single-json`.
pub async fn resolve_playlist(
    bin: &Path,
    page_url: &str,
    max_entries: Option<usize>,
    timeout: Duration,
) -> Result<Playlist, YtdlpError> {
    resolve_playlist_with_proxy(bin, page_url, None, max_entries, timeout).await
}

/// Resolves a playlist URL with `--flat-playlist --dump-single-json` and an optional proxy.
pub async fn resolve_playlist_with_proxy(
    bin: &Path,
    page_url: &str,
    proxy: Option<&str>,
    max_entries: Option<usize>,
    timeout: Duration,
) -> Result<Playlist, YtdlpError> {
    if !(page_url.starts_with("http://") || page_url.starts_with("https://")) {
        return Err(YtdlpError::Failed(
            "only http(s) pages can be resolved".into(),
        ));
    }
    let mut cmd = Command::new(bin);
    cmd.args([
        "--ignore-config",
        "--dump-single-json",
        "--flat-playlist",
        "--no-warnings",
        "--no-progress",
    ]);
    let mut _secret_cfg = None;
    if let Some(p) = proxy.filter(|p| !p.trim().is_empty()) {
        if p.contains('@') {
            let cfg = PrivateConfig::write(&format!("--proxy {p}\n"))?;
            cmd.arg("--config-locations").arg(&cfg.0);
            _secret_cfg = Some(cfg);
        } else {
            cmd.args(["--proxy", p]);
        }
    }
    cmd.args(["--", page_url])
        .stdin(std::process::Stdio::null())
        .kill_on_drop(true);
    let out = tokio::time::timeout(timeout, cmd.output())
        .await
        .map_err(|_| YtdlpError::Timeout(timeout.as_secs()))??;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        let line = err
            .lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("unknown error");
        return Err(YtdlpError::Failed(line.trim().chars().take(300).collect()));
    }
    parse_playlist(
        &String::from_utf8_lossy(&out.stdout),
        max_entries.unwrap_or(5000),
    )
}

/// A yt-dlp config file readable only by this user, deleted on drop.
struct PrivateConfig(std::path::PathBuf);

impl PrivateConfig {
    fn write(content: &str) -> std::io::Result<Self> {
        use std::io::Write;
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let path = std::env::temp_dir().join(format!(
            "downloadforge-ytdlp-{}-{nonce}.conf",
            std::process::id()
        ));
        let mut opts = std::fs::OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut f = opts.open(&path)?;
        f.write_all(content.as_bytes())?;
        Ok(Self(path))
    }
}

impl Drop for PrivateConfig {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}
