use std::process::Stdio;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::process::Command;

#[tokio::test]
async fn test_bridge_ping_and_clean_exit() {
    let bridge_bin = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../target/debug/downloadforge-bridge"
    );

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

#[tokio::test]
async fn test_bridge_rules_action() {
    let bridge_bin = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../target/debug/downloadforge-bridge"
    );

    let mut child = Command::new(bridge_bin)
        .arg("chrome-extension://knldjmfmopnpolahpmmgbagdohdnhkik/")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("Failed to spawn downloadforge-bridge");

    let mut stdin = child.stdin.take().expect("Failed to open stdin");
    let mut stdout = child.stdout.take().expect("Failed to open stdout");

    // Send Rules request
    let rules_msg = b"{\"action\":\"rules\"}";
    let len_prefix = (rules_msg.len() as u32).to_le_bytes();

    stdin.write_all(&len_prefix).await.unwrap();
    stdin.write_all(rules_msg).await.unwrap();
    stdin.flush().await.unwrap();

    let mut resp_len_buf = [0u8; 4];
    stdout.read_exact(&mut resp_len_buf).await.unwrap();
    let resp_len = u32::from_le_bytes(resp_len_buf);

    let mut resp_body = vec![0u8; resp_len as usize];
    stdout.read_exact(&mut resp_body).await.unwrap();

    let json: serde_json::Value = serde_json::from_slice(&resp_body).unwrap();
    assert_eq!(json["ok"], true);
    assert!(json.get("rules").is_some());
    let rules = &json["rules"];
    assert_eq!(rules["browser_integration"], true);
    assert!(rules["monitored_extensions"]
        .as_str()
        .unwrap()
        .contains("ZIP"));

    drop(stdin);
    let status = child.wait().await.unwrap();
    assert!(status.success());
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
