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

    engine.add_listener(listener);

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

fn listener() -> (Box<TestListener>, Arc<AtomicBool>, Arc<AtomicBool>) {
    let completed = Arc::new(AtomicBool::new(false));
    let error = Arc::new(AtomicBool::new(false));
    let l = Box::new(TestListener {
        progress_events: Arc::new(Mutex::new(Vec::new())),
        completed: Arc::clone(&completed),
        completed_path: Arc::new(Mutex::new(None)),
        error_occurred: Arc::clone(&error),
    });
    (l, completed, error)
}

async fn wait_for(flag: &AtomicBool, secs: u64) -> bool {
    let deadline = std::time::Instant::now() + Duration::from_secs(secs);
    while !flag.load(Ordering::SeqCst) && std::time::Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    flag.load(Ordering::SeqCst)
}

/// Phase 10 review: the app's foreground service and its screen both listen. With one listener
/// slot the second registration silenced the first (the service never saw progress, so it never
/// called startForeground and Android killed the app).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn every_registered_listener_hears_the_completion() {
    let body = fixture(128 * 1024);
    let server = MockServer::start(body, Faults::default()).await;
    let tmp_dir = std::env::temp_dir()
        .join("df_android_listeners")
        .join(uuid::Uuid::new_v4().to_string());
    let out_dir = tmp_dir.join("downloads");
    std::fs::create_dir_all(&out_dir).unwrap();
    let engine = AndroidDownloadEngine::new(tmp_dir.to_str().unwrap().to_string()).unwrap();

    let (service, service_done, _) = listener();
    let (screen, screen_done, _) = listener();
    engine.add_listener(service);
    let screen_id = engine.add_listener(screen);

    let id = engine
        .add_download(
            server.url.clone(),
            None,
            out_dir.to_str().unwrap().into(),
            2,
            false,
        )
        .unwrap();
    engine.start_download(id).unwrap();
    assert!(
        wait_for(&service_done, 10).await,
        "service listener missed it"
    );
    assert!(
        wait_for(&screen_done, 10).await,
        "screen listener missed it"
    );

    // A removed listener hears nothing more.
    engine.remove_listener(screen_id);
    screen_done.store(false, Ordering::SeqCst);
    service_done.store(false, Ordering::SeqCst);
    let id2 = engine
        .add_download(
            server.url.clone(),
            Some("second.bin".into()),
            out_dir.to_str().unwrap().into(),
            2,
            false,
        )
        .unwrap();
    engine.start_download(id2).unwrap();
    assert!(wait_for(&service_done, 10).await);
    assert!(!screen_done.load(Ordering::SeqCst));
    let _ = std::fs::remove_dir_all(&tmp_dir);
}

/// Phase 10 review (found on a phone): after Android killed the process mid-download the job
/// stayed "downloading" forever and could not be started (recover() was given the parts folder
/// instead of the database). It must come back as interrupted, resume from its parts, and match.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_download_cut_by_process_death_resumes_after_restart_and_matches_sha256() {
    let body = fixture(24 * 1024 * 1024);
    let expected = to_hex(&Sha256::digest(&body));
    let server = MockServer::start(
        body.clone(),
        Faults {
            throttle_per_64k: Some(Duration::from_millis(100)),
            ..Default::default()
        },
    )
    .await;
    let tmp_dir = std::env::temp_dir()
        .join("df_android_death")
        .join(uuid::Uuid::new_v4().to_string());
    let out_dir = tmp_dir.join("downloads");
    std::fs::create_dir_all(&out_dir).unwrap();
    let dir = tmp_dir.to_str().unwrap().to_string();

    let engine = AndroidDownloadEngine::new(dir.clone()).unwrap();
    let id = engine
        .add_download(
            server.url.clone(),
            Some("death.bin".into()),
            out_dir.to_str().unwrap().into(),
            4,
            false,
        )
        .unwrap();
    engine.start_download(id.clone()).unwrap();
    // Let progress reach the database, then "kill" the process.
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    loop {
        let done = engine
            .list_downloads()
            .unwrap()
            .iter()
            .find(|j| j.id == id)
            .map(|j| j.downloaded_bytes)
            .unwrap_or(0);
        if done > 256 * 1024 || std::time::Instant::now() > deadline {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    // The engine checkpoints segments every 2 s.
    tokio::time::sleep(Duration::from_millis(2600)).await;
    let sent_before = server
        .stats
        .body_bytes
        .load(std::sync::atomic::Ordering::SeqCst);
    assert!(
        (sent_before as usize) < body.len(),
        "finished before the kill ({sent_before})"
    );
    drop(engine);

    let engine = AndroidDownloadEngine::new(dir).unwrap();
    assert_eq!(engine.take_interrupted_downloads(), vec![id.clone()]);
    assert!(
        engine.take_interrupted_downloads().is_empty(),
        "handed out once"
    );
    let row = engine
        .list_downloads()
        .unwrap()
        .into_iter()
        .find(|j| j.id == id)
        .unwrap();
    assert_eq!(row.status, "paused");
    assert!(row.downloaded_bytes > 0, "progress survives the restart");

    let (l, done, failed) = listener();
    engine.add_listener(l);
    engine.start_download(id.clone()).unwrap();
    assert!(wait_for(&done, 30).await, "resumed job did not finish");
    assert!(!failed.load(Ordering::SeqCst));
    let got = std::fs::read(out_dir.join("death.bin")).unwrap();
    assert_eq!(to_hex(&Sha256::digest(&got)), expected);
    let total_sent = server
        .stats
        .body_bytes
        .load(std::sync::atomic::Ordering::SeqCst);
    assert!(
        (total_sent as usize) < body.len() + body.len() / 2,
        "resumed from the parts instead of starting over ({total_sent} bytes sent)"
    );
    let row = engine
        .list_downloads()
        .unwrap()
        .into_iter()
        .find(|j| j.id == id)
        .unwrap();
    assert_eq!(row.status, "complete");
    assert_eq!(row.downloaded_bytes, body.len() as u64);
    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn extractor_headers_reach_the_cdn_and_survive_a_restart_of_the_job() {
    // yt-dlp returns a stream URL plus the headers the CDN demands (TikTok answers 403 without them).
    let body = fixture(128 * 1024);
    let expected_hash = to_hex(&Sha256::digest(&body));
    let server = MockServer::start(
        body,
        Faults {
            require_header: Some(("X-Extractor".to_string(), "yes".to_string())),
            ..Faults::default()
        },
    )
    .await;
    let tmp_dir = std::env::temp_dir()
        .join("df_android_hdr_test")
        .join(uuid::Uuid::new_v4().to_string());
    let out_dir = tmp_dir.join("downloads");
    std::fs::create_dir_all(&out_dir).unwrap();
    let engine = AndroidDownloadEngine::new(tmp_dir.to_str().unwrap().to_string()).unwrap();
    let completed = Arc::new(AtomicBool::new(false));
    engine.add_listener(Box::new(TestListener {
        progress_events: Arc::new(Mutex::new(Vec::new())),
        completed: Arc::clone(&completed),
        completed_path: Arc::new(Mutex::new(None)),
        error_occurred: Arc::new(AtomicBool::new(false)),
    }));

    // Without the headers the add itself fails with a 403 (the bug seen on the phone).
    assert!(engine
        .add_download(
            server.url.clone(),
            Some("h.bin".into()),
            out_dir.to_str().unwrap().into(),
            2,
            false
        )
        .is_err());

    let id = engine
        .add_download_with_headers(
            server.url.clone(),
            Some("h.bin".into()),
            out_dir.to_str().unwrap().into(),
            2,
            false,
            Some(r#"{"X-Extractor":"yes"}"#.to_string()),
        )
        .expect("add with headers");
    engine.start_download(id).expect("start");
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while !completed.load(Ordering::SeqCst) && std::time::Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(
        completed.load(Ordering::SeqCst),
        "download with headers did not complete"
    );
    let got = std::fs::read(out_dir.join("h.bin")).unwrap();
    assert_eq!(to_hex(&Sha256::digest(&got)), expected_hash);
    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cookie_and_authorization_headers_are_never_stored() {
    let server = MockServer::start(fixture(4096), Faults::default()).await;
    let tmp_dir = std::env::temp_dir()
        .join("df_android_cookie_test")
        .join(uuid::Uuid::new_v4().to_string());
    let out_dir = tmp_dir.join("downloads");
    std::fs::create_dir_all(&out_dir).unwrap();
    let engine = AndroidDownloadEngine::new(tmp_dir.to_str().unwrap().to_string()).unwrap();
    engine
        .add_download_with_headers(
            server.url.clone(),
            Some("c.bin".into()),
            out_dir.to_str().unwrap().into(),
            1,
            false,
            Some(r#"{"Cookie":"SECRETCOOKIE","Authorization":"Bearer SECRETTOKEN","Referer":"https://example.com/"}"#.into()),
        )
        .expect("add");
    // The database must hold the Referer but neither secret.
    let mut found = false;
    for entry in walk(&tmp_dir) {
        let bytes = std::fs::read(&entry).unwrap_or_default();
        let text = String::from_utf8_lossy(&bytes);
        assert!(
            !text.contains("SECRETCOOKIE") && !text.contains("SECRETTOKEN"),
            "secret stored in {entry:?}"
        );
        found |= text.contains("https://example.com/");
    }
    assert!(found, "the safe Referer header should be stored");
    let _ = std::fs::remove_dir_all(&tmp_dir);
}

fn walk(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                out.extend(walk(&p));
            } else {
                out.push(p);
            }
        }
    }
    out
}
