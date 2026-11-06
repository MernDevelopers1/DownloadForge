use download_core::persist::{JobSnapshot, JobStore};
use download_core::state::DownloadStatus;
use download_core::{DownloadEngine, EngineConfig};
use download_storage::{DownloadKind, Storage};
use download_testkit::MockServer;
use std::fs;
use std::path::PathBuf;
use std::time::Duration;
use tokio_util::sync::CancellationToken;

fn test_dir(prefix: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!(
        "df_core_{}_{}_{}",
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
async fn test_flush_makes_prior_writes_durable() {
    let dir = test_dir("persist_flush");
    let db_path = dir.join("downloads.db");
    let store = JobStore::spawn(&db_path).expect("spawn store");

    let snapshot = JobSnapshot {
        id: "job-flush-1".to_string(),
        kind: DownloadKind::Plain,
        parent_id: None,
        url: "http://example.com/test".to_string(),
        filename: "test.bin".to_string(),
        directory: dir.clone(),
        category: "General".to_string(),
        connections: 4,
        total_bytes: Some(1024),
        status: DownloadStatus::Queued,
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
    };

    store.upsert(snapshot);
    store.flush().await;

    // Open database independently to verify write was committed
    let storage = Storage::open(&db_path).expect("open db");
    let all = storage.load_all().expect("load all");
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].0.id, "job-flush-1");
    assert_eq!(all[0].0.status, "queued");

    let _ = fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn test_state_transitions_reach_database() {
    let dir = test_dir("persist_transitions");
    let db_path = dir.join("downloads.db");
    let store = JobStore::spawn(&db_path).expect("spawn store");

    let parts_dir = dir.join("parts");
    let engine = DownloadEngine::with_config(
        &parts_dir,
        EngineConfig {
            progress_interval: Duration::from_millis(50),
            ..EngineConfig::default()
        },
    )
    .unwrap()
    .with_store(store.clone());

    let server =
        MockServer::start(vec![0xAA; 16 * 1024], download_testkit::Faults::default()).await;

    let dest_dir = dir.join("dest");
    fs::create_dir_all(&dest_dir).unwrap();

    let job = engine
        .prepare_job("trans-1", &server.url, "file.bin", dest_dir, 4)
        .await
        .unwrap();

    store.flush().await;

    // 1. Queued state reached DB
    {
        let storage = Storage::open(&db_path).unwrap();
        let all = storage.load_all().unwrap();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].0.status, "queued");
    }

    // 2. Run transfer to completion
    let (tx, _rx) = tokio::sync::mpsc::channel(100);
    let cancel = CancellationToken::new();
    let res = engine.start_download(&job.id, cancel, tx).await;
    assert!(res.is_ok());

    store.flush().await;

    // 3. Complete state reached DB
    {
        let storage = Storage::open(&db_path).unwrap();
        let all = storage.load_all().unwrap();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].0.status, "complete");
        assert_eq!(all[0].0.total_bytes, Some(16 * 1024));
        assert!(all[0].0.completed_at.is_some());
    }

    let _ = fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn test_progress_writes_are_throttled() {
    let dir = test_dir("persist_throttled");
    let db_path = dir.join("downloads.db");
    let store = JobStore::spawn(&db_path).expect("spawn store");

    let parts_dir = dir.join("parts");
    let engine = DownloadEngine::with_config(
        &parts_dir,
        EngineConfig {
            // Emits progress every 10ms
            progress_interval: Duration::from_millis(10),
            ..EngineConfig::default()
        },
    )
    .unwrap()
    .with_store(store.clone());

    // Server throttles to give the download around 0.5s of transfer time
    let faults = download_testkit::Faults {
        throttle_per_64k: Some(Duration::from_millis(60)),
        ..download_testkit::Faults::default()
    };
    let server = MockServer::start(vec![0xBB; 1024 * 1024], faults).await;

    let dest_dir = dir.join("dest");
    fs::create_dir_all(&dest_dir).unwrap();

    let job = engine
        .prepare_job("throttle-1", &server.url, "file.bin", dest_dir, 2)
        .await
        .unwrap();

    let (tx, mut rx) = tokio::sync::mpsc::channel(500);
    let cancel = CancellationToken::new();

    let h = tokio::spawn({
        let engine = engine.clone();
        let job_id = job.id.clone();
        let cancel = cancel.clone();
        async move { engine.start_download(&job_id, cancel, tx).await }
    });

    let mut event_count = 0;
    while let Some(_event) = rx.recv().await {
        event_count += 1;
    }

    let _ = h.await.unwrap();
    store.flush().await;

    // There should be dozens of ProgressEvents emitted (e.g. > 20)
    assert!(
        event_count >= 15,
        "Expected >= 15 progress events, got {}",
        event_count
    );

    // But segment replacement writes in store are throttled (at most every 2s, plus completion = at most 2 writes)
    assert!(
        store.segment_write_count("throttle-1") <= 3,
        "Segment writes must be throttled, got {}",
        store.segment_write_count("throttle-1")
    );

    let _ = fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn db_write_failure_surfaces_as_engine_db() {
    let dir = test_dir("persist-db-err");
    let db_path = dir.join("downloads.db");
    let store = JobStore::spawn(&db_path).unwrap();

    let parts_dir = dir.join("parts");
    let engine = DownloadEngine::new(&parts_dir)
        .unwrap()
        .with_store(store.clone());

    let server =
        MockServer::start(vec![0xAA; 256 * 1024], download_testkit::Faults::default()).await;
    let dest_dir = dir.join("dest");
    fs::create_dir_all(&dest_dir).unwrap();

    let job = engine
        .prepare_job("err-job-1", &server.url, "file.bin", dest_dir, 2)
        .await
        .unwrap();

    // Make database read-only after startup
    store.make_read_only_for_test();
    store.flush().await;

    let (tx, mut rx) = tokio::sync::mpsc::channel(50);
    let cancel = CancellationToken::new();

    let res = engine.start_download(&job.id, cancel, tx).await;

    // Must return an EngineError::Database error
    assert!(res.is_err(), "Expected database error, got: {:?}", res);
    let err = res.unwrap_err();
    assert_eq!(err.code(), "ENGINE_DB");

    // Must surface as a ProgressEvent with error_code = "ENGINE_DB"
    let mut saw_engine_db_event = false;
    while let Ok(event) = rx.try_recv() {
        if event.error_code.as_deref() == Some("ENGINE_DB") {
            saw_engine_db_event = true;
            assert_eq!(event.status, DownloadStatus::Error);
        }
    }
    assert!(
        saw_engine_db_event,
        "Expected a ProgressEvent with error_code == ENGINE_DB"
    );

    let _ = fs::remove_dir_all(&dir);
}

/// Phase 1 review fix: the engine's snapshots used to write `category = 'General'` on every
/// upsert, silently undoing `df_download_set_category`. A user-set category must survive the
/// job's whole lifecycle (start, progress, completion).
#[tokio::test]
async fn user_category_survives_engine_upserts() {
    let dir = test_dir("category");
    let db = dir.join("downloads.db");
    let srv = MockServer::start(
        download_testkit::fixture(512 * 1024),
        download_testkit::Faults::default(),
    )
    .await;
    let store = JobStore::spawn(&db).unwrap();
    let engine = DownloadEngine::new(dir.join("parts"))
        .unwrap()
        .with_store(store.clone());
    let job = engine
        .prepare_job("cat-job", &srv.url, "f.bin", dir.join("out"), 2)
        .await
        .unwrap();
    store.flush().await;

    // The FFI writes the category through its own connection.
    let other = Storage::open(&db).unwrap();
    assert!(other.set_category(&job.id, "Video").unwrap());

    let (tx, mut rx) = tokio::sync::mpsc::channel(1000);
    tokio::spawn(async move { while rx.recv().await.is_some() {} });
    engine
        .start_download(&job.id, CancellationToken::new(), tx)
        .await
        .unwrap();
    store.flush().await;

    let rows = other.load_all().unwrap();
    let (rec, _) = rows.iter().find(|(r, _)| r.id == job.id).unwrap();
    assert_eq!(rec.status, "complete");
    assert_eq!(
        rec.category, "Video",
        "engine upsert overwrote the category"
    );
    let _ = fs::remove_dir_all(&dir);
}

/// Phase 5 review (A5.11): per-job overrides and queue membership are user-owned. Phase 5 wrote
/// them in every engine upsert, so the first progress snapshot reset `queue_name` to NULL.
#[tokio::test]
async fn user_overrides_and_queue_survive_engine_upserts() {
    let dir = test_dir("overrides");
    let db = dir.join("downloads.db");
    let srv = MockServer::start(
        download_testkit::fixture(256 * 1024),
        download_testkit::Faults::default(),
    )
    .await;
    let store = JobStore::spawn(&db).unwrap();
    let engine = DownloadEngine::new(dir.join("parts"))
        .unwrap()
        .with_store(store.clone());
    let job = engine
        .prepare_job("ovr-job", &srv.url, "f.bin", dir.join("out"), 2)
        .await
        .unwrap();
    store.flush().await;

    let other = Storage::open(&db).unwrap();
    assert!(other
        .set_job_overrides(&job.id, Some(512), Some("overwrite"), Some("Nightly"))
        .unwrap());

    let (tx, mut rx) = tokio::sync::mpsc::channel(1000);
    tokio::spawn(async move { while rx.recv().await.is_some() {} });
    engine
        .start_download(&job.id, CancellationToken::new(), tx)
        .await
        .unwrap();
    store.flush().await;

    let rec = other.get_download(&job.id).unwrap().unwrap();
    assert_eq!(rec.status, "complete");
    assert_eq!(
        rec.queue_name.as_deref(),
        Some("Nightly"),
        "engine upsert cleared the queue"
    );
    assert_eq!(rec.speed_limit, 512);
    assert_eq!(rec.file_exists_policy.as_deref(), Some("overwrite"));
    let _ = fs::remove_dir_all(&dir);
}
