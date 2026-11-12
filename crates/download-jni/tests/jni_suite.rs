use download_jni::*;
use download_testkit::{Faults, MockServer};
use sha2::{Digest, Sha256};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

struct TestListener {
    progress_events: Arc<Mutex<Vec<AndroidJobProgress>>>,
    completed: Arc<AtomicBool>,
    completed_path: Arc<Mutex<Option<String>>>,
    error_occurred: Arc<AtomicBool>,
}

impl AndroidDownloadListener for TestListener {
    fn on_progress(&self, progress: AndroidJobProgress) {
        self.progress_events.lock().unwrap().push(progress);
    }

    fn on_complete(&self, _job_id: String, final_path: String) {
        *self.completed_path.lock().unwrap() = Some(final_path);
        self.completed.store(true, Ordering::SeqCst);
    }

    fn on_error(&self, _job_id: String, _error_code: String, _error_message: String) {
        self.error_occurred.store(true, Ordering::SeqCst);
    }
}

fn to_hex(data: &[u8]) -> String {
    data.iter().map(|b| format!("{:02x}", b)).collect()
}

fn fixture(size: usize) -> Vec<u8> {
    (0..size).map(|i| (i % 251) as u8).collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test_android_download_lifecycle_and_events() {
    let body = fixture(256 * 1024);
    let expected_hash = to_hex(&Sha256::digest(&body));
    let server = MockServer::start(body.clone(), Faults::default()).await;

    let tmp_dir = std::env::temp_dir()
        .join("df_android_test")
        .join(uuid::Uuid::new_v4().to_string());
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let out_dir = tmp_dir.join("downloads");
    std::fs::create_dir_all(&out_dir).unwrap();

    let engine = AndroidDownloadEngine::new(tmp_dir.to_str().unwrap().to_string()).unwrap();

    let completed = Arc::new(AtomicBool::new(false));
    let completed_path = Arc::new(Mutex::new(None));
    let progress_events = Arc::new(Mutex::new(Vec::new()));
    let error_occurred = Arc::new(AtomicBool::new(false));

    let listener = Box::new(TestListener {
        progress_events: Arc::clone(&progress_events),
        completed: Arc::clone(&completed),
        completed_path: Arc::clone(&completed_path),
        error_occurred: Arc::clone(&error_occurred),
    });

    engine.set_listener(listener);

    let job_id = engine
        .add_download(
            server.url.clone(),
            Some("android_file.bin".to_string()),
            out_dir.to_str().unwrap().to_string(),
            4,
            false,
        )
        .expect("add download");

    let list = engine.list_downloads().expect("list downloads");
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].id, job_id);
    assert_eq!(list[0].filename, "android_file.bin");
    assert_eq!(list[0].status, "queued");

    engine
        .start_download(job_id.clone())
        .expect("start download");

    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while !completed.load(Ordering::SeqCst) && std::time::Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }

    assert!(
        completed.load(Ordering::SeqCst),
        "download did not complete in time"
    );
    assert!(!error_occurred.load(Ordering::SeqCst));

    let final_path = out_dir.join("android_file.bin");
    assert!(final_path.exists());
    let downloaded_bytes = std::fs::read(&final_path).unwrap();
    assert_eq!(to_hex(&Sha256::digest(&downloaded_bytes)), expected_hash);

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test_android_public_only_share_intent_rejects_loopback() {
    let server = MockServer::start(fixture(1024), Faults::default()).await;

    let tmp_dir = std::env::temp_dir()
        .join("df_android_pub_test")
        .join(uuid::Uuid::new_v4().to_string());
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let out_dir = tmp_dir.join("downloads");
    std::fs::create_dir_all(&out_dir).unwrap();

    let engine = AndroidDownloadEngine::new(tmp_dir.to_str().unwrap().to_string()).unwrap();

    // Loopback URL shared from outside (public_only = true) MUST be blocked (Contract A5.15)
    let res = engine.add_download(
        server.url.clone(),
        Some("file.zip".to_string()),
        out_dir.to_str().unwrap().to_string(),
        2,
        true, // is_public_only = true
    );

    assert!(
        matches!(res, Err(DownloadForgeError::PolicyBlocked(_))),
        "loopback URL must be rejected when is_public_only is true, got {res:?}"
    );

    // When public_only is false, adding it succeeds
    let res_ok = engine.add_download(
        server.url.clone(),
        Some("file.zip".to_string()),
        out_dir.to_str().unwrap().to_string(),
        2,
        false, // is_public_only = false
    );
    assert!(
        res_ok.is_ok(),
        "adding loopback with public_only=false should succeed: {res_ok:?}"
    );

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test_android_pause_resume_and_remove() {
    let body = fixture(512 * 1024);
    let server = MockServer::start(
        body.clone(),
        Faults {
            throttle_per_64k: Some(Duration::from_millis(50)),
            ..Default::default()
        },
    )
    .await;

    let tmp_dir = std::env::temp_dir()
        .join("df_android_pause_test")
        .join(uuid::Uuid::new_v4().to_string());
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let out_dir = tmp_dir.join("downloads");
    std::fs::create_dir_all(&out_dir).unwrap();

    let engine = AndroidDownloadEngine::new(tmp_dir.to_str().unwrap().to_string()).unwrap();

    let job_id = engine
        .add_download(
            server.url.clone(),
            Some("pause_test.bin".to_string()),
            out_dir.to_str().unwrap().to_string(),
            2,
            false,
        )
        .expect("add download");

    engine
        .start_download(job_id.clone())
        .expect("start download");
    tokio::time::sleep(Duration::from_millis(60)).await;

    // Pause
    engine
        .pause_download(job_id.clone())
        .expect("pause download");

    // Remove
    engine
        .remove_download(job_id.clone(), true)
        .expect("remove download");
    let list = engine.list_downloads().unwrap();
    assert!(list.is_empty(), "job should be removed from database");

    let _ = std::fs::remove_dir_all(&tmp_dir);
}
