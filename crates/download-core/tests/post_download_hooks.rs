//! P3-9: post-download actions run through the engine, with the exact final path, and never
//! for a download that ends in Error. (The first version of this test called the hook function
//! directly; the engine never invoked it.)

use download_core::engine::{DownloadEngine, ProgressEvent};
use download_core::hooks::PostDownloadConfig;
use download_files::checksum::{ChecksumAlgorithm, ExpectedChecksum};
use download_testkit::{fixture, Faults, MockServer};
use std::fs;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

static SEQ: AtomicU32 = AtomicU32::new(0);

fn scratch() -> PathBuf {
    let n = SEQ.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("df-hooks-{}-{}", std::process::id(), n));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("parts")).unwrap();
    fs::create_dir_all(dir.join("out")).unwrap();
    dir
}

/// A fake scanner that appends every argument it receives, one per line.
#[cfg(unix)]
fn fake_scanner(dir: &Path) -> (PathBuf, PathBuf) {
    let log = dir.join("av_scan.log");
    let script = dir.join("fake av.sh");
    fs::write(
        &script,
        format!(
            "#!/bin/sh\nfor a in \"$@\"; do echo \"ARG:$a\" >> \"{}\"; done\nexit 0\n",
            log.display()
        ),
    )
    .unwrap();
    let mut perms = fs::metadata(&script).unwrap().permissions();
    perms.set_mode(0o755);
    fs::set_permissions(&script, perms).unwrap();
    (script, log)
}

#[cfg(windows)]
fn fake_scanner(dir: &Path) -> (PathBuf, PathBuf) {
    // Exercise CreateProcess with a native executable, without cmd.exe parsing the path.
    let source = dir.join("scanner.rs");
    let exe = dir.join("fake av.exe");
    fs::write(
        &source,
        r#"fn main() {
            let log = std::env::current_exe().unwrap().with_file_name("av_scan.log");
            let args: String = std::env::args().skip(1).map(|a| format!("ARG:{a}\n")).collect();
            std::fs::write(log, args).unwrap();
        }"#,
    )
    .unwrap();
    assert!(std::process::Command::new("rustc")
        .arg(source)
        .arg("-o")
        .arg(&exe)
        .status()
        .unwrap()
        .success());
    (exe, dir.join("av_scan.log"))
}

fn engine_with_scanner(dir: &Path, script: &Path) -> DownloadEngine {
    let engine = DownloadEngine::new(dir.join("parts")).unwrap();
    engine.set_post_download_config(PostDownloadConfig {
        antivirus_enabled: true,
        antivirus_command: script.to_str().unwrap().to_string(),
        antivirus_args: "--quiet".to_string(),
        open_file: false,
        open_folder: false,
    });
    engine
}

async fn run(engine: &DownloadEngine, id: &str) -> Result<PathBuf, download_core::EngineError> {
    let (tx, mut rx) = mpsc::channel::<ProgressEvent>(256);
    let drain = tokio::spawn(async move { while rx.recv().await.is_some() {} });
    let r = engine
        .start_download(id, CancellationToken::new(), tx)
        .await;
    drain.await.unwrap();
    r
}

#[tokio::test]
async fn completed_download_runs_scanner_with_exact_path() {
    let dir = scratch();
    let (script, log) = fake_scanner(&dir);
    let server = MockServer::start(fixture(200 * 1024), Faults::default()).await;
    let engine = engine_with_scanner(&dir, &script);
    engine
        .prepare_job(
            "ok",
            &server.url,
            "payload; $(touch x) with spaces.bin",
            dir.join("out"),
            2,
        )
        .await
        .unwrap();
    let dest = run(&engine, "ok").await.unwrap();

    let logged = fs::read_to_string(&log).expect("scanner was not run for a completed file");
    let args: Vec<&str> = logged.lines().collect();
    // Extra args first, then the path as ONE argument (no shell word-splitting or expansion).
    assert_eq!(
        args,
        vec!["ARG:--quiet".to_string(), format!("ARG:{}", dest.display())]
    );
    assert!(!dir.join("x").exists() && !Path::new("x").exists());
}

#[tokio::test]
async fn failed_download_never_runs_scanner() {
    let dir = scratch();
    let (script, log) = fake_scanner(&dir);
    let server = MockServer::start(fixture(64 * 1024), Faults::default()).await;
    let engine = engine_with_scanner(&dir, &script);
    // Reaches finalize (the latest point a hook could fire) and then fails verification.
    engine
        .prepare_job("bad", &server.url, "bad.bin", dir.join("out"), 1)
        .await
        .unwrap();
    engine
        .set_job_checksum(
            "bad",
            ExpectedChecksum::new(ChecksumAlgorithm::Sha256, "00"),
        )
        .await
        .unwrap();
    let err = run(&engine, "bad").await.unwrap_err();
    assert_eq!(err.code(), "CHECKSUM_MISMATCH");
    assert!(
        !log.exists(),
        "scanner ran for a download that ended in Error"
    );
}

#[tokio::test]
async fn adaptive_track_does_not_run_scanner() {
    let dir = scratch();
    let (script, log) = fake_scanner(&dir);
    let server = MockServer::start(fixture(32 * 1024), Faults::default()).await;
    let engine = engine_with_scanner(&dir, &script);
    // A track of an adaptive job (parent set) is an intermediate file; the muxed output is
    // scanned by the caller instead.
    engine
        .prepare_job_with_parent_auth(
            "track",
            Some("parent".to_string()),
            &server.url,
            "video.part.mp4",
            dir.join("out"),
            1,
            None,
        )
        .await
        .unwrap();
    run(&engine, "track").await.unwrap();
    assert!(
        !log.exists(),
        "scanner ran on an intermediate adaptive track"
    );
}
