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
}

/// Parses `yt-dlp --dump-single-json` output.
pub fn parse(json: &str) -> Result<Resolved, YtdlpError> {
    let info: RawInfo =
        serde_json::from_str(json).map_err(|e| YtdlpError::BadOutput(e.to_string()))?;
    if info.kind.as_deref() == Some("playlist") {
        return Err(YtdlpError::Failed(
            "this is a playlist; open a single video".into(),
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

/// The yt-dlp to run: the configured path if it is a runnable file, else `yt-dlp` on `PATH`.
pub fn find(configured: Option<&Path>) -> Option<PathBuf> {
    if let Some(p) = configured.filter(|p| !p.as_os_str().is_empty()) {
        return runnable(p).then(|| p.to_path_buf());
    }
    let exe = if cfg!(windows) {
        "yt-dlp.exe"
    } else {
        "yt-dlp"
    };
    std::env::var_os("PATH").and_then(|paths| {
        std::env::split_paths(&paths)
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
