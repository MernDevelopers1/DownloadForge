use std::process::Stdio;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::process::Command;

#[tokio::test]
async fn test_bridge_ping_and_clean_exit() {
    let bridge_bin = env!("CARGO_BIN_EXE_downloadforge-bridge");

    let mut child = Command::new(bridge_bin)
        .arg("chrome-extension://knldjmfmopnpolahpmmgbagdohdnhkik/")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("Failed to spawn downloadforge-bridge");

    let mut stdin = child.stdin.take().expect("Failed to open stdin");
    let mut stdout = child.stdout.take().expect("Failed to open stdout");

    // 1. Send Ping frame
    let ping_msg = b"{\"action\":\"ping\"}";
    let len_prefix = (ping_msg.len() as u32).to_le_bytes();

    stdin.write_all(&len_prefix).await.unwrap();
    stdin.write_all(ping_msg).await.unwrap();
    stdin.flush().await.unwrap();

    // 2. Read Response frame
    let mut resp_len_buf = [0u8; 4];
    stdout.read_exact(&mut resp_len_buf).await.unwrap();
    let resp_len = u32::from_le_bytes(resp_len_buf);

    let mut resp_body = vec![0u8; resp_len as usize];
    stdout.read_exact(&mut resp_body).await.unwrap();

    let json: serde_json::Value = serde_json::from_slice(&resp_body).unwrap();
    assert_eq!(json["ok"], true);
    assert_eq!(json["engine"], "DownloadForge Native");

    // 3. Drop stdin to simulate browser tab closing
    drop(stdin);

    // 4. Verify bridge process exits cleanly
    let status = child.wait().await.unwrap();
    assert!(status.success());
}

/// Sends one framed request to a bridge whose data directory is `data_home` and returns the reply.
async fn bridge_request(data_home: &std::path::Path, msg: &[u8]) -> serde_json::Value {
    let mut child = Command::new(env!("CARGO_BIN_EXE_downloadforge-bridge"))
        .arg("chrome-extension://knldjmfmopnpolahpmmgbagdohdnhkik/")
        // Never read the real user's settings: point every platform's data dir at the sandbox.
        .env("XDG_DATA_HOME", data_home)
        .env("LOCALAPPDATA", data_home)
        .env("DOWNLOADFORGE_IPC_INFO", data_home.join("no-ipc.json"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("Failed to spawn downloadforge-bridge");
    let mut stdin = child.stdin.take().unwrap();
    let mut stdout = child.stdout.take().unwrap();
    stdin
        .write_all(&(msg.len() as u32).to_le_bytes())
        .await
        .unwrap();
    stdin.write_all(msg).await.unwrap();
    stdin.flush().await.unwrap();
    let mut len = [0u8; 4];
    stdout.read_exact(&mut len).await.unwrap();
    let mut body = vec![0u8; u32::from_le_bytes(len) as usize];
    stdout.read_exact(&mut body).await.unwrap();
    drop(stdin);
    assert!(child.wait().await.unwrap().success());
    serde_json::from_slice(&body).unwrap()
}

/// P6-1: the interception rules the user saves in Options (engine settings in downloads.db)
/// are what the bridge hands the extension.
#[tokio::test]
async fn test_bridge_rules_action() {
    let home = std::env::temp_dir().join(format!("df-bridge-rules-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);

    // No database yet: built-in defaults.
    let json = bridge_request(&home, b"{\"action\":\"rules\",\"protocolVersion\":2}").await;
    assert_eq!(json["ok"], true);
    assert_eq!(json["protocolVersion"], 2);
    assert_eq!(json["rules"]["browser_integration"], true);
    assert!(json["rules"]["monitored_extensions"]
        .as_str()
        .unwrap()
        .contains("ZIP"));

    // The desktop saved custom rules.
    let parts = home.join("DownloadForge").join("parts");
    std::fs::create_dir_all(&parts).unwrap();
    {
        let storage = download_storage::Storage::open(parts.join("downloads.db")).unwrap();
        storage
            .set_setting("general.browser_integration", "false")
            .unwrap();
        storage
            .set_setting("file_types.monitored_extensions", "ISO MKV")
            .unwrap();
        storage
            .set_setting("file_types.min_size_bytes", "4096")
            .unwrap();
        storage
            .set_setting("file_types.excluded_sites", "*.intranet.example")
            .unwrap();
    }
    let json = bridge_request(&home, b"{\"action\":\"rules\",\"protocolVersion\":2}").await;
    let rules = &json["rules"];
    assert_eq!(rules["browser_integration"], false);
    assert_eq!(rules["monitored_extensions"], "ISO MKV");
    assert_eq!(rules["min_size_bytes"], 4096);
    assert_eq!(rules["excluded_sites"], "*.intranet.example");
    let _ = std::fs::remove_dir_all(&home);
}

#[tokio::test]
async fn test_bridge_batch_links_action() {
    let bridge_bin = env!("CARGO_BIN_EXE_downloadforge-bridge");

    let mut child = Command::new(bridge_bin)
        .arg("chrome-extension://knldjmfmopnpolahpmmgbagdohdnhkik/")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("Failed to spawn downloadforge-bridge");

    let mut stdin = child.stdin.take().expect("Failed to open stdin");
    let mut stdout = child.stdout.take().expect("Failed to open stdout");

    // Send batch_links request with only invalid URLs (should error out cleanly without needing desktop IPC)
    let batch_msg =
        b"{\"action\":\"batch_links\",\"links\":[{\"url\":\"ftp://invalid.com/file.bin\"}]}";
    let len_prefix = (batch_msg.len() as u32).to_le_bytes();

    stdin.write_all(&len_prefix).await.unwrap();
    stdin.write_all(batch_msg).await.unwrap();
    stdin.flush().await.unwrap();

    let mut resp_len_buf = [0u8; 4];
    stdout.read_exact(&mut resp_len_buf).await.unwrap();
    let resp_len = u32::from_le_bytes(resp_len_buf);

    let mut resp_body = vec![0u8; resp_len as usize];
    stdout.read_exact(&mut resp_body).await.unwrap();

    let json: serde_json::Value = serde_json::from_slice(&resp_body).unwrap();
    assert_eq!(json["ok"], false);
    assert!(json["error"]
        .as_str()
        .unwrap()
        .contains("No valid HTTP/HTTPS links"));

    drop(stdin);
    let status = child.wait().await.unwrap();
    assert!(status.success());
}

#[tokio::test]
async fn test_bridge_protocol_version_mismatch() {
    let bridge_bin = env!("CARGO_BIN_EXE_downloadforge-bridge");

    let mut child = Command::new(bridge_bin)
        .arg("chrome-extension://knldjmfmopnpolahpmmgbagdohdnhkik/")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("Failed to spawn downloadforge-bridge");

    let mut stdin = child.stdin.take().expect("Failed to open stdin");
    let mut stdout = child.stdout.take().expect("Failed to open stdout");

    // Send ping with wrong protocolVersion
    let ping_msg = b"{\"action\":\"ping\",\"protocolVersion\":999}";
    let len_prefix = (ping_msg.len() as u32).to_le_bytes();

    stdin.write_all(&len_prefix).await.unwrap();
    stdin.write_all(ping_msg).await.unwrap();
    stdin.flush().await.unwrap();

    let mut resp_len_buf = [0u8; 4];
    stdout.read_exact(&mut resp_len_buf).await.unwrap();
    let resp_len = u32::from_le_bytes(resp_len_buf);

    let mut resp_body = vec![0u8; resp_len as usize];
    stdout.read_exact(&mut resp_body).await.unwrap();

    let json: serde_json::Value = serde_json::from_slice(&resp_body).unwrap();
    assert_eq!(json["ok"], false);
    assert!(json["error"]
        .as_str()
        .unwrap()
        .contains("Bridge protocol version mismatch"));

    drop(stdin);
    let status = child.wait().await.unwrap();
    assert!(status.success());
}

#[tokio::test]
async fn test_bridge_rejects_malformed_json_and_schema_violation() {
    let bridge_bin = env!("CARGO_BIN_EXE_downloadforge-bridge");

    let mut child = Command::new(bridge_bin)
        .arg("chrome-extension://knldjmfmopnpolahpmmgbagdohdnhkik/")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("Failed to spawn downloadforge-bridge");

    let mut stdin = child.stdin.take().expect("Failed to open stdin");
    let mut stdout = child.stdout.take().expect("Failed to open stdout");

    // Send missing required action
    let bad_msg = b"{\"not_an_action\":\"test\"}";
    let len_prefix = (bad_msg.len() as u32).to_le_bytes();

    stdin.write_all(&len_prefix).await.unwrap();
    stdin.write_all(bad_msg).await.unwrap();
    stdin.flush().await.unwrap();

    let mut resp_len_buf = [0u8; 4];
    stdout.read_exact(&mut resp_len_buf).await.unwrap();
    let resp_len = u32::from_le_bytes(resp_len_buf);

    let mut resp_body = vec![0u8; resp_len as usize];
    stdout.read_exact(&mut resp_body).await.unwrap();

    let json: serde_json::Value = serde_json::from_slice(&resp_body).unwrap();
    assert_eq!(json["ok"], false);
    assert!(json["error"].as_str().is_some());

    drop(stdin);
    let status = child.wait().await.unwrap();
    assert!(status.success());
}

/// P7-7: the format chosen in the video panel (MP3, M4A, SRT...) reaches the desktop, so the
/// file is really converted; unknown formats are dropped. Uses a fake desktop socket.
#[cfg(unix)]
#[tokio::test]
async fn test_bridge_forwards_the_chosen_output_format() {
    use tokio::io::AsyncBufReadExt;
    let dir = std::env::temp_dir().join(format!("df-bridge-fmt-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let sock = dir.join("desktop.sock");
    let listener = tokio::net::UnixListener::bind(&sock).unwrap();
    let info = dir.join("ipc.json");
    std::fs::write(
        &info,
        serde_json::json!({"socket": sock, "token": "tok"}).to_string(),
    )
    .unwrap();

    for (fmt, expected) in [
        ("mp3", serde_json::json!("mp3")),
        ("exe", serde_json::Value::Null),
    ] {
        let msg = serde_json::json!({"action": "download", "protocolVersion": 2,
            "url": "https://cdn.example/a/audio.m4a", "filename": "Song.mp3", "outputFormat": fmt})
        .to_string();
        let mut child = Command::new(env!("CARGO_BIN_EXE_downloadforge-bridge"))
            .arg("chrome-extension://knldjmfmopnpolahpmmgbagdohdnhkik/")
            .env("DOWNLOADFORGE_IPC_INFO", &info)
            .env("XDG_DATA_HOME", &dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let mut stdin = child.stdin.take().unwrap();
        stdin
            .write_all(&(msg.len() as u32).to_le_bytes())
            .await
            .unwrap();
        stdin.write_all(msg.as_bytes()).await.unwrap();
        stdin.flush().await.unwrap();
        let (conn, _) = tokio::time::timeout(std::time::Duration::from_secs(10), listener.accept())
            .await
            .unwrap()
            .unwrap();
        let mut line = String::new();
        tokio::io::BufReader::new(conn)
            .read_line(&mut line)
            .await
            .unwrap();
        let payload: serde_json::Value = serde_json::from_str(&line).unwrap();
        assert_eq!(payload["action"], "download");
        assert_eq!(payload["output_format"], expected, "{fmt}");
        drop(stdin);
        let _ = child.wait().await;
    }

    // P8-0a: inline DASH manifest is forwarded with base_url to the desktop IPC socket
    {
        let manifest_xml = "<MPD><Period><AdaptationSet><Representation id=\"1\" bandwidth=\"1000\"><BaseURL>seg.mp4</BaseURL></Representation></AdaptationSet></Period></MPD>";
        let msg = serde_json::json!({
            "action": "download",
            "protocolVersion": 2,
            "url": "",
            "dashManifest": manifest_xml,
            "baseUrl": "https://instagram.example.com/p/C0000000002/",
            "filename": "post.mp4"
        })
        .to_string();

        let mut child = Command::new(env!("CARGO_BIN_EXE_downloadforge-bridge"))
            .arg("chrome-extension://knldjmfmopnpolahpmmgbagdohdnhkik/")
            .env("DOWNLOADFORGE_IPC_INFO", &info)
            .env("XDG_DATA_HOME", &dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();

        let mut stdin = child.stdin.take().unwrap();
        stdin
            .write_all(&(msg.len() as u32).to_le_bytes())
            .await
            .unwrap();
        stdin.write_all(msg.as_bytes()).await.unwrap();
        stdin.flush().await.unwrap();

        let (conn, _) = tokio::time::timeout(std::time::Duration::from_secs(10), listener.accept())
            .await
            .unwrap()
            .unwrap();

        let mut line = String::new();
        tokio::io::BufReader::new(conn)
            .read_line(&mut line)
            .await
            .unwrap();

        let payload: serde_json::Value = serde_json::from_str(&line).unwrap();
        assert_eq!(payload["action"], "download");
        assert_eq!(payload["dash_manifest"], manifest_xml);
        assert_eq!(
            payload["base_url"],
            "https://instagram.example.com/p/C0000000002/"
        );
        assert_eq!(payload["category"], "Video");

        drop(stdin);
        let _ = child.wait().await;
    }

    // Phase 12F-b review R-4: the Facebook height row's short side reaches the desktop
    // (a value outside 144..=4320 is dropped).
    for (sent, expected) in [
        (serde_json::json!(540), serde_json::json!(540)),
        (serde_json::json!(99999), serde_json::Value::Null),
    ] {
        let manifest_xml = "<MPD><Period><AdaptationSet contentType=\"video\"><Representation id=\"v\" bandwidth=\"1\" width=\"540\" height=\"960\"><BaseURL>https://video.example.com/v.mp4</BaseURL></Representation></AdaptationSet></Period></MPD>";
        let msg = serde_json::json!({
            "action": "download",
            "protocolVersion": 2,
            "url": "",
            "dashManifest": manifest_xml,
            "dashHeight": sent,
            "filename": "reel 540p.mp4"
        })
        .to_string();
        let mut child = Command::new(env!("CARGO_BIN_EXE_downloadforge-bridge"))
            .arg("chrome-extension://knldjmfmopnpolahpmmgbagdohdnhkik/")
            .env("DOWNLOADFORGE_IPC_INFO", &info)
            .env("XDG_DATA_HOME", &dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let mut stdin = child.stdin.take().unwrap();
        stdin
            .write_all(&(msg.len() as u32).to_le_bytes())
            .await
            .unwrap();
        stdin.write_all(msg.as_bytes()).await.unwrap();
        stdin.flush().await.unwrap();
        let (conn, _) = tokio::time::timeout(std::time::Duration::from_secs(10), listener.accept())
            .await
            .unwrap()
            .unwrap();
        let mut line = String::new();
        tokio::io::BufReader::new(conn)
            .read_line(&mut line)
            .await
            .unwrap();
        let payload: serde_json::Value = serde_json::from_str(&line).unwrap();
        assert_eq!(payload["dash_manifest"], manifest_xml);
        assert_eq!(payload["dash_height"], expected, "{sent}");
        drop(stdin);
        let _ = child.wait().await;
    }

    let _ = std::fs::remove_dir_all(&dir);
}

/// Review fix (Phase 12F): the extension's "Download playlist" sends `{action: "playlist"}`.
/// The bridge must hand it to the desktop (which opens the playlist dialog) with the page's
/// headers, so the desktop keeps public_only; a non-HTTP URL is refused before any IPC.
#[tokio::test]
async fn test_bridge_forwards_a_playlist_request_to_the_desktop() {
    use tokio::io::AsyncBufReadExt;
    let dir = std::env::temp_dir().join(format!("df-bridge-pl-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    let refused = bridge_request(
        &dir,
        br#"{"action":"playlist","protocolVersion":2,"url":"file:///etc/passwd","headers":{}}"#,
    )
    .await;
    assert_eq!(refused["ok"], false, "{refused}");

    #[cfg(unix)]
    let sock = dir.join("desktop.sock");
    #[cfg(unix)]
    let listener = tokio::net::UnixListener::bind(&sock).unwrap();
    #[cfg(windows)]
    let sock = format!(r"\\.\pipe\df-bridge-pl-{}", std::process::id());
    #[cfg(windows)]
    let listener = tokio::net::windows::named_pipe::ServerOptions::new()
        .first_pipe_instance(true)
        .create(&sock)
        .unwrap();
    let info = dir.join("ipc.json");
    std::fs::write(
        &info,
        serde_json::json!({"socket": sock, "token": "tok"}).to_string(),
    )
    .unwrap();
    let msg = serde_json::json!({"action": "playlist", "protocolVersion": 2,
        "url": "https://www.youtube.com/playlist?list=PL123",
        "headers": {"cookie": "SID=1", "user-agent": "UA/1"}})
    .to_string();
    let mut child = Command::new(env!("CARGO_BIN_EXE_downloadforge-bridge"))
        .arg("chrome-extension://knldjmfmopnpolahpmmgbagdohdnhkik/")
        .env("DOWNLOADFORGE_IPC_INFO", &info)
        .env("XDG_DATA_HOME", &dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    stdin
        .write_all(&(msg.len() as u32).to_le_bytes())
        .await
        .unwrap();
    stdin.write_all(msg.as_bytes()).await.unwrap();
    stdin.flush().await.unwrap();
    let timeout = std::time::Duration::from_secs(10);
    #[cfg(unix)]
    let (conn, _) = tokio::time::timeout(timeout, listener.accept())
        .await
        .expect("the bridge never contacted the desktop")
        .unwrap();
    #[cfg(windows)]
    let conn = {
        tokio::time::timeout(timeout, listener.connect())
            .await
            .expect("the bridge never contacted the desktop")
            .unwrap();
        listener
    };
    let mut line = String::new();
    tokio::io::BufReader::new(conn)
        .read_line(&mut line)
        .await
        .unwrap();
    let payload: serde_json::Value = serde_json::from_str(&line).unwrap();
    assert_eq!(payload["action"], "playlist");
    assert_eq!(
        payload["url"],
        "https://www.youtube.com/playlist?list=PL123"
    );
    assert_eq!(payload["headers"]["cookie"], "SID=1");
    assert_eq!(payload["headers"]["user-agent"], "UA/1");
    drop(stdin);
    let _ = child.wait().await;
    let _ = std::fs::remove_dir_all(&dir);
}
