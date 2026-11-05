use download_core::engine::DownloadEngine;
use download_files::FileExistsPolicy;
use download_testkit::{fixture, sha256_hex, Faults, MockServer};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

static SEQ: AtomicU32 = AtomicU32::new(0);

fn scratch() -> std::path::PathBuf {
    let n = SEQ.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("df-duplicates-{}-{}", std::process::id(), n));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("parts")).unwrap();
    std::fs::create_dir_all(dir.join("out")).unwrap();
    dir
}

#[tokio::test]
async fn test_duplicate_active_url_returns_existing_job_id() {
    let server = MockServer::start(
        fixture(1024 * 1024),
        Faults {
            throttle_per_64k: Some(Duration::from_millis(100)),
            ..Default::default()
        },
    )
    .await;

    let dir = scratch();
    let engine = DownloadEngine::new(dir.join("parts")).unwrap();

    let job1 = engine
        .prepare_job("job-orig", &server.url, "dup.bin", dir.join("out"), 2)
        .await
        .unwrap();

    let (tx1, mut rx1) = mpsc::channel(100);
    tokio::spawn(async move { while rx1.recv().await.is_some() {} });

    let cancel = CancellationToken::new();
    let e = engine.clone();
    let c = cancel.clone();
    let id1 = job1.id.clone();
    let _task = tokio::spawn(async move { e.start_download(&id1, c, tx1).await });

    // Wait until job1 is actively downloading
    tokio::time::sleep(Duration::from_millis(50)).await;

    // Check duplicate detection
    let found = engine.find_active_job_by_url(&server.url).await;
    assert_eq!(found, Some("job-orig".to_string()));

    cancel.cancel();
}

#[tokio::test]
async fn test_file_exists_policy_rename() {
    let data = fixture(64 * 1024);
    let expected_hash = sha256_hex(&data);
    let server = MockServer::start(data, Default::default()).await;

    let dir = scratch();
    let out_dir = dir.join("out");
    let original_file = out_dir.join("doc.dat");
    std::fs::write(&original_file, b"original content").unwrap();

    let engine = DownloadEngine::new(dir.join("parts")).unwrap();
    engine.set_file_exists_policy(FileExistsPolicy::Rename);

    let job = engine
        .prepare_job("job-rename", &server.url, "doc.dat", out_dir.clone(), 2)
        .await
        .unwrap();

    let (tx, mut rx) = mpsc::channel(100);
    tokio::spawn(async move { while rx.recv().await.is_some() {} });

    let dest = engine
        .start_download(&job.id, CancellationToken::new(), tx)
        .await
        .unwrap();

    // Policy Rename: doc (1).dat created, doc.dat preserved
    assert_eq!(dest, out_dir.join("doc (1).dat"));
    assert_eq!(std::fs::read(&original_file).unwrap(), b"original content");
    assert_eq!(sha256_hex(&std::fs::read(&dest).unwrap()), expected_hash);
}

#[tokio::test]
async fn test_file_exists_policy_overwrite() {
    let data = fixture(64 * 1024);
    let expected_hash = sha256_hex(&data);
    let server = MockServer::start(data, Default::default()).await;

    let dir = scratch();
    let out_dir = dir.join("out");
    let target_file = out_dir.join("overwrite.dat");
    std::fs::write(&target_file, b"old stale bytes").unwrap();

    let engine = DownloadEngine::new(dir.join("parts")).unwrap();
    engine.set_file_exists_policy(FileExistsPolicy::Overwrite);

    let job = engine
        .prepare_job(
            "job-overwrite",
            &server.url,
            "overwrite.dat",
            out_dir.clone(),
            2,
        )
        .await
        .unwrap();

    let (tx, mut rx) = mpsc::channel(100);
    tokio::spawn(async move { while rx.recv().await.is_some() {} });

    let dest = engine
        .start_download(&job.id, CancellationToken::new(), tx)
        .await
        .unwrap();

    // Policy Overwrite: target_file was overwritten in-place
    assert_eq!(dest, target_file);
    assert_eq!(sha256_hex(&std::fs::read(&dest).unwrap()), expected_hash);
}

#[tokio::test]
async fn test_file_exists_policy_ask_fails_with_already_exists() {
    let data = fixture(64 * 1024);
    let server = MockServer::start(data, Default::default()).await;

    let dir = scratch();
    let out_dir = dir.join("out");
    let target_file = out_dir.join("prompt.dat");
    std::fs::write(&target_file, b"existing user file").unwrap();

    let engine = DownloadEngine::new(dir.join("parts")).unwrap();
    engine.set_file_exists_policy(FileExistsPolicy::Ask);

    let job = engine
        .prepare_job("job-ask", &server.url, "prompt.dat", out_dir.clone(), 2)
        .await
        .unwrap();

    let (tx, mut rx) = mpsc::channel(100);
    tokio::spawn(async move { while rx.recv().await.is_some() {} });

    let res = engine
        .start_download(&job.id, CancellationToken::new(), tx)
        .await;

    assert!(res.is_err());
    let err = res.unwrap_err();
    assert_eq!(err.code(), "FILE_ALREADY_EXISTS");
}

/// P4-2 review: the user answered `Ask` with "Overwrite" before the job started. The per-job
/// override must win over the engine-wide `Ask`, and the file must be complete and correct.
#[tokio::test]
async fn per_job_overwrite_beats_global_ask() {
    let data = fixture(256 * 1024);
    let expected_hash = sha256_hex(&data);
    let server = MockServer::start(data, Default::default()).await;

    let dir = scratch();
    let out_dir = dir.join("out");
    let target_file = out_dir.join("answered.dat");
    std::fs::write(&target_file, b"older copy").unwrap();

    let engine = DownloadEngine::new(dir.join("parts")).unwrap();
    engine.set_file_exists_policy(FileExistsPolicy::Ask);

    let job = engine
        .prepare_job(
            "job-answered",
            &server.url,
            "answered.dat",
            out_dir.clone(),
            4,
        )
        .await
        .unwrap();
    assert!(
        engine
            .set_job_file_exists_policy(&job.id, Some(FileExistsPolicy::Overwrite))
            .await
    );
    assert!(
        !engine
            .set_job_file_exists_policy("no-such-job", Some(FileExistsPolicy::Overwrite))
            .await
    );

    let (tx, mut rx) = mpsc::channel(100);
    tokio::spawn(async move { while rx.recv().await.is_some() {} });
    let dest = engine
        .start_download(&job.id, CancellationToken::new(), tx)
        .await
        .expect("per-job overwrite must complete");

    assert_eq!(dest, target_file);
    assert_eq!(sha256_hex(&std::fs::read(&dest).unwrap()), expected_hash);
    // The override is per job: the engine-wide policy is still Ask.
    assert_eq!(engine.file_exists_policy(), FileExistsPolicy::Ask);
}
