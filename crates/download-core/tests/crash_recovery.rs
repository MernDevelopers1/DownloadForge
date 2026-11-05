#![cfg(unix)]

use download_core::engine::DownloadEngine;
use download_core::persist::JobStore;
use download_core::state::DownloadStatus;
use download_testkit::{fixture, sha256_hex, MockServer};
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::Duration;
use tokio_util::sync::CancellationToken;

fn make_test_dir(prefix: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!(
        "df_crash_test_{}_{}_{}",
        prefix,
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&p).unwrap();
    p
}

fn find_crash_child_bin() -> PathBuf {
    let mut bin = std::env::current_exe().expect("current exe");
    bin.pop();
    if bin.ends_with("deps") {
        bin.pop();
    }
    bin.push("examples");
    bin.push("crash_child");

    if !bin.exists() {
        let is_release = bin.to_string_lossy().contains("release");
        let mut cmd = Command::new("cargo");
        cmd.args(["build", "-p", "download-core", "--example", "crash_child"]);
        if is_release {
            cmd.arg("--release");
        }
        let status = cmd.status().expect("cargo build crash_child");
        assert!(status.success(), "cargo build crash_child must succeed");
    }
    assert!(
        bin.exists(),
        "crash_child binary was not found at {:?}",
        bin
    );
    bin
}

async fn run_crash_iteration(iter: usize, bin: &PathBuf) {
    let test_dir = make_test_dir(&format!("iter_{}", iter));
    let db_path = test_dir.join("downloads.db");
    let parts_dir = test_dir.join("parts");

    // 8 MiB fixture with throttle so 4 connections take ~3-5 seconds
    let data = fixture(8 * 1024 * 1024);
    let expected_sha = sha256_hex(&data);
    let faults = download_testkit::Faults {
        throttle_per_64k: Some(Duration::from_millis(40)),
        ..download_testkit::Faults::default()
    };
    let server = MockServer::start(data, faults).await;

    // Spawn crash_child subprocess
    let mut child = Command::new(bin)
        .arg(&server.url)
        .arg(&test_dir)
        .arg("crashed.bin")
        .arg("4")
        .stdout(Stdio::piped())
        .spawn()
        .expect("spawn crash_child");

    let stdout = child.stdout.take().expect("child stdout");
    let (ready_tx, ready_rx) = tokio::sync::oneshot::channel();
    std::thread::spawn(move || {
        let mut reader = BufReader::new(stdout);
        let mut line = String::new();
        loop {
            line.clear();
            if reader.read_line(&mut line).unwrap_or(0) == 0 {
                break;
            }
            if line.trim() == "READY" {
                let _ = ready_tx.send(());
                break;
            }
        }
    });

    let _ = tokio::time::timeout(Duration::from_secs(5), ready_rx).await;

    // Delay between 50ms and 1500ms before killing with SIGKILL
    let delay_ms = 50 + (((iter as u64 * 313) + 79) % 1450);
    tokio::time::sleep(Duration::from_millis(delay_ms)).await;

    // Forcefully terminate child with SIGKILL
    unsafe {
        libc::kill(child.id() as libc::pid_t, libc::SIGKILL);
    }
    let _ = child.kill();
    let _ = child.wait();

    // In-process crash recovery
    let store = JobStore::spawn(&db_path).expect("spawn store for recovery");
    let engine = DownloadEngine::new(&parts_dir)
        .expect("create engine for recovery")
        .with_store(store.clone());

    let recovered = engine.recover(&db_path).await.expect("engine recover");
    assert_eq!(
        recovered.len(),
        1,
        "Iteration {}: expected exactly 1 recovered job",
        iter
    );
    let rec = &recovered[0];

    let dest_path = if rec.job.status == DownloadStatus::Complete {
        rec.final_path
            .clone()
            .unwrap_or_else(|| test_dir.join("dest").join("crashed.bin"))
    } else {
        assert_eq!(
            rec.job.status,
            DownloadStatus::Paused,
            "Iteration {}: recovered job must be in Paused state when interrupted",
            iter
        );

        // Resume transfer to completion
        let (tx, mut rx) = tokio::sync::mpsc::channel(100);
        tokio::spawn(async move {
            while let Some(_evt) = rx.recv().await {}
        });

        let cancel = CancellationToken::new();
        let path = engine
            .start_download(&rec.job.id, cancel, tx)
            .await
            .expect("resume to completion");

        store.flush().await;
        path
    };

    // Check byte-exact integrity
    let final_bytes = std::fs::read(&dest_path).expect("read assembled file");
    let actual_sha = sha256_hex(&final_bytes);
    assert_eq!(
        actual_sha, expected_sha,
        "Iteration {}: SHA256 mismatch after crash recovery",
        iter
    );

    let _ = std::fs::remove_dir_all(&test_dir);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn crash_recovery_10_iterations() {
    let bin = find_crash_child_bin();
    for iter in 0..10 {
        run_crash_iteration(iter, &bin).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore]
async fn crash_recovery_50_iterations() {
    let bin = find_crash_child_bin();
    for iter in 0..50 {
        run_crash_iteration(iter, &bin).await;
    }
}
