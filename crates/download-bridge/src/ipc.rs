//! Bridge → desktop IPC client.
//!
//! The desktop app publishes `{"socket": ..., "token": ...}` in `<data dir>/ipc.json` (mode 0600)
//! at startup. Every message carries the token; the endpoint is a per-user Unix socket on Linux
//! and a named pipe on Windows. See `desktop/include/AppPaths.h` and `IpcProtocol.h` for the peer.

use serde::Deserialize;
use std::path::PathBuf;
use std::time::Duration;
use tokio::io::AsyncWriteExt;

#[derive(Debug, Clone, Deserialize)]
pub struct IpcInfo {
    pub socket: String,
    pub token: String,
}

/// Mirrors `AppPaths::dataDir()` (QStandardPaths::GenericDataLocation + "/DownloadForge").
pub fn data_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("DownloadForge"))
    }
    #[cfg(target_os = "macos")]
    {
        std::env::var_os("HOME")
            .map(|h| PathBuf::from(h).join("Library/Application Support/DownloadForge"))
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        std::env::var_os("XDG_DATA_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
            .map(|d| d.join("DownloadForge"))
    }
}

pub fn read_info() -> Option<IpcInfo> {
    let path = std::env::var_os("DOWNLOADFORGE_IPC_INFO")
        .map(PathBuf::from)
        .or_else(|| data_dir().map(|d| d.join("ipc.json")))?;
    let raw = std::fs::read(path).ok()?;
    serde_json::from_slice(&raw).ok()
}

async fn send_once(info: &IpcInfo, line: &[u8]) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        let mut stream = tokio::net::UnixStream::connect(&info.socket).await?;
        stream.write_all(line).await?;
        stream.flush().await?;
        stream.shutdown().await
    }
    #[cfg(windows)]
    {
        let socket_name = if info.socket.starts_with(r"\\.\pipe\") {
            info.socket.clone()
        } else {
            format!(r"\\.\pipe\{}", info.socket)
        };
        let mut pipe = tokio::net::windows::named_pipe::ClientOptions::new().open(&socket_name)?;
        pipe.write_all(line).await?;
        pipe.flush().await
    }
}

/// Adds the auth token and frames the message as one JSON line.
pub fn frame(payload: &serde_json::Value, token: &str) -> Vec<u8> {
    let mut msg = payload.clone();
    if let Some(obj) = msg.as_object_mut() {
        obj.insert("token".into(), serde_json::Value::String(token.to_string()));
    }
    let mut bytes = serde_json::to_vec(&msg).unwrap_or_default();
    bytes.push(b'\n');
    bytes
}

const LAUNCHED_BY_BRIDGE: &str = "DOWNLOADFORGE_LAUNCHED_BY_BRIDGE";

fn desktop_binary_name() -> &'static str {
    if cfg!(windows) {
        "downloadforge-desktop.exe"
    } else {
        "downloadforge-desktop"
    }
}

fn desktop_gui_path() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("DOWNLOADFORGE_DESKTOP").map(PathBuf::from) {
        if p.is_file() {
            return Some(p);
        }
    }
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    let candidates = [
        dir.join(desktop_binary_name()),
        dir.join(if cfg!(windows) {
            "downloadforge.exe"
        } else {
            "downloadforge"
        }),
        dir.join("../../desktop/build").join(desktop_binary_name()),
    ];
    candidates.into_iter().find(|p| p.is_file())
}

pub fn launch_desktop() {
    if std::env::var_os(LAUNCHED_BY_BRIDGE).is_some() {
        return;
    }
    match desktop_gui_path() {
        Some(gui) => {
            eprintln!("[DownloadForge Bridge] starting desktop app: {:?}", gui);
            let _ = std::process::Command::new(gui)
                .env(LAUNCHED_BY_BRIDGE, "1")
                .spawn();
        }
        None => {
            eprintln!("[DownloadForge Bridge] desktop app not found; set DOWNLOADFORGE_DESKTOP")
        }
    }
}

/// Delivers a message to the desktop app, launching it once if it is not running.
pub async fn deliver(payload: &serde_json::Value) -> bool {
    let mut launched = false;
    for _ in 0..80 {
        if let Some(info) = read_info() {
            if send_once(&info, &frame(payload, &info.token)).await.is_ok() {
                return true;
            }
        }
        if !launched {
            launched = true;
            launch_desktop();
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_adds_token_and_newline() {
        let bytes = frame(&serde_json::json!({"action": "show_window"}), "abc");
        assert_eq!(*bytes.last().unwrap(), b'\n');
        let v: serde_json::Value = serde_json::from_slice(&bytes[..bytes.len() - 1]).unwrap();
        assert_eq!(v["token"], "abc");
        assert_eq!(v["action"], "show_window");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn delivers_to_socket_from_info_file() {
        let dir = std::env::temp_dir().join(format!("df-bridge-ipc-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let sock = dir.join("ipc.sock");
        let _ = std::fs::remove_file(&sock);
        let listener = tokio::net::UnixListener::bind(&sock).unwrap();
        let info = dir.join("ipc.json");
        std::fs::write(
            &info,
            serde_json::json!({"socket": sock, "token": "t0k"}).to_string(),
        )
        .unwrap();
        // SAFETY (test only): single-threaded setup before the bridge code reads the variable.
        unsafe { std::env::set_var("DOWNLOADFORGE_IPC_INFO", &info) };

        let server = tokio::spawn(async move {
            use tokio::io::AsyncReadExt;
            let (mut s, _) = listener.accept().await.unwrap();
            let mut buf = Vec::new();
            s.read_to_end(&mut buf).await.unwrap();
            buf
        });
        assert!(
            deliver(&serde_json::json!({"action": "download", "url": "https://example.com/a"}))
                .await
        );
        let got: serde_json::Value =
            serde_json::from_slice(server.await.unwrap().trim_ascii_end()).unwrap();
        assert_eq!(got["token"], "t0k");
        assert_eq!(got["url"], "https://example.com/a");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
