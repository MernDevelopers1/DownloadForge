use download_core::persist::JobStore;
use download_core::state::DownloadStatus;
use download_core::{DownloadEngine, EngineConfig, EngineError};
use download_storage::{DownloadKind, SegmentRecord, Storage};
use download_testkit::{fixture, sha256_hex, MockServer};
use std::fs;
use std::path::PathBuf;
use std::time::Duration;
use tokio_util::sync::CancellationToken;

fn test_dir(prefix: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!(
        "df_core_recovery_{}_{}_{}",
        prefix,
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(&p).unwrap();
    p
}

#[tokio::test]
async fn test_recovery_load_resume_sha_match() {
    let dir = test_dir("load_resume");
    let db_path = dir.join("downloads.db");
    let parts_dir = dir.join("parts");
    let dest_dir = dir.join("dest");
    fs::create_dir_all(&dest_dir).unwrap();

    let data = fixture(256 * 1024);
    let expected_sha = sha256_hex(&data);
    let faults = download_testkit::Faults {
        throttle_per_64k: Some(Duration::from_millis(150)),
        ..download_testkit::Faults::default()
    };
    let server = MockServer::start(data, faults).await;

    // 1. Initial engine: prepare job and download partial
    {
        let store = JobStore::spawn(&db_path).expect("spawn store");
        let engine = DownloadEngine::with_config(
            &parts_dir,
            EngineConfig {
                progress_interval: Duration::from_millis(10),
                ..EngineConfig::default()
            },
        )
        .unwrap()
        .with_store(store.clone());

        let job = engine
            .prepare_job(
                "job-rec-1",
                &server.url,
                "recovered.bin",
                dest_dir.clone(),
                4,
            )
            .await
            .unwrap();

        let (tx, _rx) = tokio::sync::mpsc::channel(100);
        let cancel = CancellationToken::new();

        // Cancel mid-transfer
        let cancel_clone = cancel.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(40)).await;
            cancel_clone.cancel();
        });

        let res = engine.start_download(&job.id, cancel, tx).await;
        assert!(matches!(res, Err(EngineError::Cancelled)));
        store.flush().await;
    }

    // 2. Second engine: startup recovery
    {
        let store = JobStore::spawn(&db_path).expect("spawn store 2");
        let engine = DownloadEngine::with_config(&parts_dir, EngineConfig::default())
            .unwrap()
            .with_store(store.clone());

        let recovered = engine.recover(&db_path).await.expect("recover");
        assert_eq!(recovered.len(), 1);
        let rec = &recovered[0];
        assert_eq!(rec.job.id, "job-rec-1");
        assert_eq!(rec.job.status, DownloadStatus::Paused);

        // Resume to completion
        let (tx, _rx) = tokio::sync::mpsc::channel(100);
        let cancel = CancellationToken::new();
        let path = engine
            .start_download(&rec.job.id, cancel, tx)
            .await
            .expect("resume download");

        let on_disk = fs::read(&path).expect("read file");
        assert_eq!(sha256_hex(&on_disk), expected_sha);
    }

    let _ = fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn test_recovery_reconciles_short_and_long_part_files() {
    let dir = test_dir("reconcile_parts");
    let db_path = dir.join("downloads.db");
    let parts_dir = dir.join("parts");

    // Prepopulate DB with a download having 2 segments, each recorded as 1000 bytes
    let storage = Storage::open(&db_path).unwrap();
    storage
        .upsert_download(&download_storage::DownloadRecord {
            id: "job-recon".to_string(),
            kind: DownloadKind::Plain,
            parent_id: None,
            url: "https://example.com/test.bin".to_string(),
            filename: "test.bin".to_string(),
            directory: dir.to_string_lossy().to_string(),
            category: "General".to_string(),
            connections: 2,
            total_bytes: Some(4000),
            status: "downloading".to_string(), // will become paused
            validator: None,
            ranges: true,
            safe_headers_json: "{}".to_string(),
            public_only: false,
            error_code: None,
            error_message: None,
            final_path: None,
            created_at: "2026-11-05T10:00:00Z".to_string(),
            updated_at: "2026-11-05T10:00:00Z".to_string(),
            completed_at: None,
            speed_limit: 0,
            file_exists_policy: None,
            queue_name: None,
        })
        .unwrap();

    let segs = vec![
        SegmentRecord {
            download_id: "job-recon".to_string(),
            idx: 0,
            start: 0,
            end: 1999,
            downloaded: 1000,
            done: false,
        },
        SegmentRecord {
            download_id: "job-recon".to_string(),
            idx: 1,
            start: 2000,
            end: 3999,
            downloaded: 1000,
            done: false,
        },
    ];
    let mut storage_mut = storage;
    storage_mut.replace_segments("job-recon", &segs).unwrap();

    // Create part files on disk:
    // part 0 is shorter than recorded: 800 bytes (rewind to 800)
    // part 1 is longer than recorded: 1200 bytes (truncate to 1000)
    let job_parts_dir = parts_dir.join("job-recon");
    fs::create_dir_all(&job_parts_dir).unwrap();
    fs::write(job_parts_dir.join("0.part"), vec![0xAA; 800]).unwrap();
    fs::write(job_parts_dir.join("1.part"), vec![0xBB; 1200]).unwrap();

    let engine = DownloadEngine::with_config(&parts_dir, EngineConfig::default()).unwrap();
    let recovered = engine.recover(&db_path).await.expect("recover");
    assert_eq!(recovered.len(), 1);

    let rec_job = &recovered[0].job;
    assert_eq!(rec_job.status, DownloadStatus::Paused);
    assert_eq!(rec_job.chunker.segments[0].downloaded, 800);
    assert_eq!(rec_job.chunker.segments[1].downloaded, 1000);

    // Verify 1.part was truncated to 1000 bytes on disk
    let p1_len = fs::metadata(job_parts_dir.join("1.part")).unwrap().len();
    assert_eq!(p1_len, 1000);

    let _ = fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn test_recovery_missing_parts_directory_restarts_from_zero() {
    let dir = test_dir("missing_parts");
    let db_path = dir.join("downloads.db");
    let parts_dir = dir.join("parts");

    let mut storage = Storage::open(&db_path).unwrap();
    storage
        .upsert_download(&download_storage::DownloadRecord {
            id: "job-missing".to_string(),
            kind: DownloadKind::Plain,
            parent_id: None,
            url: "https://example.com/missing.bin".to_string(),
            filename: "missing.bin".to_string(),
            directory: dir.to_string_lossy().to_string(),
            category: "General".to_string(),
            connections: 2,
            total_bytes: Some(2000),
            status: "downloading".to_string(),
            validator: None,
            ranges: true,
            safe_headers_json: "{}".to_string(),
            public_only: false,
            error_code: None,
            error_message: None,
            final_path: None,
            created_at: "2026-11-05T10:00:00Z".to_string(),
            updated_at: "2026-11-05T10:00:00Z".to_string(),
            completed_at: None,
            speed_limit: 0,
            file_exists_policy: None,
            queue_name: None,
        })
        .unwrap();

    let segs = vec![
        SegmentRecord {
            download_id: "job-missing".to_string(),
            idx: 0,
            start: 0,
            end: 999,
            downloaded: 500,
            done: false,
        },
        SegmentRecord {
            download_id: "job-missing".to_string(),
            idx: 1,
            start: 1000,
            end: 1999,
            downloaded: 500,
            done: false,
        },
    ];
    storage.replace_segments("job-missing", &segs).unwrap();

    // Do NOT create parts directory.
    let engine = DownloadEngine::with_config(&parts_dir, EngineConfig::default()).unwrap();
    let recovered = engine.recover(&db_path).await.expect("recover");
    assert_eq!(recovered.len(), 1);

    let rec_job = &recovered[0].job;
    assert_eq!(rec_job.chunker.segments[0].downloaded, 0);
    assert_eq!(rec_job.chunker.segments[1].downloaded, 0);
    assert!(!rec_job.chunker.segments[0].done);
    assert!(!rec_job.chunker.segments[1].done);

    let _ = fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn test_recovery_corrupt_or_missing_row_never_yields_complete() {
    let dir = test_dir("missing_row");
    let parts_dir = dir.join("parts");
    let engine = DownloadEngine::with_config(&parts_dir, EngineConfig::default()).unwrap();

    let (tx, _rx) = tokio::sync::mpsc::channel(10);
    let cancel = CancellationToken::new();

    // Missing job returns NotFound
    let res = engine.start_download("non-existent-id", cancel, tx).await;
    assert!(matches!(res, Err(EngineError::NotFound(_))));

    let _ = fs::remove_dir_all(&dir);
}
