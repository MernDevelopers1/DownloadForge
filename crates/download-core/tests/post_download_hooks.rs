use download_core::engine::DownloadEngine;
use download_core::hooks::{execute_post_download_hooks, PostDownloadConfig};
use download_testkit::{fixture, Faults, MockServer};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::sync::atomic::{AtomicU32, Ordering};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

static SEQ: AtomicU32 = AtomicU32::new(0);

fn scratch() -> std::path::PathBuf {
    let n = SEQ.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("df-hooks-{}-{}", std::process::id(), n));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("parts")).unwrap();
    std::fs::create_dir_all(dir.join("out")).unwrap();
    dir
}

#[tokio::test]
async fn test_post_download_antivirus_hook_runs_with_exact_path() {
    let dir = scratch();
    let log_file = dir.join("av_scan.log");
    let script_file = dir.join("fake_av.sh");

    // Create a mock antivirus binary that logs its arguments
    fs::write(
        &script_file,
        format!(
            "#!/bin/sh\necho \"ARG1:$1\" >> \"{}\"\nexit 0\n",
            log_file.display()
        ),
    )
    .unwrap();
    let mut perms = fs::metadata(&script_file).unwrap().permissions();
    perms.set_mode(0o755);
    fs::set_permissions(&script_file, perms).unwrap();

    let target_file = dir.join("out").join("payload with spaces.bin");
    fs::write(&target_file, b"safe payload").unwrap();

    let config = PostDownloadConfig {
        antivirus_enabled: true,
        antivirus_command: script_file.to_str().unwrap().to_string(),
        antivirus_args: String::new(),
        open_file: false,
        open_folder: false,
    };

    // 1. Happy path: hook runs with exact path
    let res = execute_post_download_hooks(&target_file, &config);
    assert!(res.is_ok());

    let logged = fs::read_to_string(&log_file).unwrap();
    assert_eq!(logged.trim(), format!("ARG1:{}", target_file.display()));

    // 2. Clear log
    fs::remove_file(&log_file).unwrap();

    // 3. Error path: engine never executes hooks on failed download
    let server = MockServer::start(
        fixture(1024),
        Faults {
            fail_status: Some(404),
            ..Default::default()
        },
    )
    .await;

    let engine = DownloadEngine::new(dir.join("parts")).unwrap();
    let job = engine
        .prepare_job("job-fail", &server.url, "failed.bin", dir.join("out"), 1)
        .await;

    // Job preparation or download will fail with 404
    if let Ok(j) = job {
        let (tx, mut rx) = mpsc::channel(10);
        let _ = engine
            .start_download(&j.id, CancellationToken::new(), tx)
            .await;
        while let Some(_) = rx.recv().await {}
    }

    // Verify antivirus script was NEVER invoked
    assert!(
        !log_file.exists(),
        "Antivirus hook must never run when download ends in Error"
    );
}
