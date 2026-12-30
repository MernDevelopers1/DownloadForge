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
async fn unnamed_android_job_honours_attachment_filename() {
    let server = MockServer::start(
        fixture(4096),
        Faults {
            content_disposition: Some("attachment; filename=Git-Setup.exe".into()),
            ..Default::default()
        },
    )
    .await;
    let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.to_str().unwrap().to_owned();
    let engine = AndroidDownloadEngine::new(path.clone()).unwrap();
    engine
        .add_download(server.url.clone(), None, path, 2, false)
        .unwrap();
    assert_eq!(
        engine.list_downloads().unwrap()[0].filename,
        "Git-Setup.exe"
    );
    drop(engine);
    let _ = std::fs::remove_dir_all(dir);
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

    let original = out_dir.join("android_file.bin");
    std::fs::write(&original, b"old content").unwrap();
    engine.overwrite_on_completion(job_id.clone()).unwrap();
    assert_eq!(std::fs::read(&original).unwrap(), b"old content");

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
    let detail = engine.get_job_progress(job_id.clone()).unwrap();
    assert_eq!(detail.status, "complete");
    assert_eq!(detail.downloaded_bytes, downloaded_bytes.len() as u64);
    assert_eq!(detail.total_bytes, detail.downloaded_bytes);
    assert_eq!(detail.percent, 100.0);
    assert_eq!(
        engine.list_downloads().unwrap()[0].downloaded_bytes,
        detail.downloaded_bytes
    );

    let other = tmp_dir.join("android_file.bin");
    std::fs::write(&other, b"other folder").unwrap();
    engine.remove_download(job_id, true).unwrap();
    assert!(!final_path.exists());
    assert_eq!(std::fs::read(other).unwrap(), b"other folder");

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
    drop(engine);
    let reopened = AndroidDownloadEngine::new(tmp_dir.to_str().unwrap().to_string()).unwrap();
    assert!(
        reopened.list_downloads().unwrap().is_empty(),
        "removed job must stay deleted after restart"
    );
    drop(reopened);

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn removing_unstarted_job_preserves_unrelated_destination() {
    let server = MockServer::start(fixture(1024), Faults::default()).await;
    let root = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
    let engine = AndroidDownloadEngine::new(root.to_str().unwrap().into()).unwrap();
    let id = engine
        .add_download(
            server.url.clone(),
            Some("archive.zip".into()),
            root.to_str().unwrap().into(),
            1,
            false,
        )
        .unwrap();
    let other = root.join("archive.zip");
    std::fs::write(&other, b"unrelated").unwrap();
    engine.remove_download(id, true).unwrap();
    assert_eq!(std::fs::read(other).unwrap(), b"unrelated");
    assert!(engine.list_downloads().unwrap().is_empty());
    drop(engine);
    let _ = std::fs::remove_dir_all(root);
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

/// Counts completions per job and remembers every status a job was reported in.
struct CountingListener {
    completed: Arc<Mutex<Vec<String>>>,
    statuses: Arc<Mutex<Vec<(String, String)>>>,
}

impl AndroidDownloadListener for CountingListener {
    fn on_progress(&self, progress: AndroidJobProgress) {
        self.statuses
            .lock()
            .unwrap()
            .push((progress.job_id, progress.status));
    }
    fn on_complete(&self, job_id: String, _final_path: String) {
        self.completed.lock().unwrap().push(job_id);
    }
    fn on_error(&self, _job_id: String, _error_code: String, _error_message: String) {}
}

type Seen = (Arc<Mutex<Vec<String>>>, Arc<Mutex<Vec<(String, String)>>>);

fn counting(engine: &AndroidDownloadEngine) -> Seen {
    let completed = Arc::new(Mutex::new(Vec::new()));
    let statuses = Arc::new(Mutex::new(Vec::new()));
    engine.add_listener(Box::new(CountingListener {
        completed: Arc::clone(&completed),
        statuses: Arc::clone(&statuses),
    }));
    (completed, statuses)
}

fn status_of(engine: &AndroidDownloadEngine, id: &str) -> String {
    engine
        .list_downloads()
        .unwrap()
        .into_iter()
        .find(|j| j.id == id)
        .map(|j| j.status)
        .unwrap_or_default()
}

fn temp_engine(tag: &str) -> (Arc<AndroidDownloadEngine>, std::path::PathBuf, String) {
    let tmp_dir = std::env::temp_dir()
        .join(tag)
        .join(uuid::Uuid::new_v4().to_string());
    let out_dir = tmp_dir.join("downloads");
    std::fs::create_dir_all(&out_dir).unwrap();
    let engine = AndroidDownloadEngine::new(tmp_dir.to_str().unwrap().to_string()).unwrap();
    (engine, tmp_dir, out_dir.to_str().unwrap().to_string())
}

/// About 0.5 s per download on one connection, so the runs overlap long enough to count them.
async fn slow_server(body: &[u8]) -> MockServer {
    MockServer::start(
        body.to_vec(),
        Faults {
            throttle_per_64k: Some(Duration::from_millis(60)),
            ..Faults::default()
        },
    )
    .await
}

/// User request 2026-11-27: the user picks how many downloads run at once. With a limit of 2,
/// four started downloads never run more than two at a time, the others wait as "queued" and
/// start as slots free up, and every file still matches byte for byte.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn parallel_limit_queues_the_rest_and_every_file_matches_sha256() {
    let body = fixture(512 * 1024);
    let expected = to_hex(&Sha256::digest(&body));
    let server = slow_server(&body).await;
    let (engine, tmp_dir, out) = temp_engine("df_android_parallel");
    let (completed, statuses) = counting(&engine);
    engine.set_max_parallel_downloads(2);
    assert_eq!(engine.max_parallel_downloads(), 2);

    let ids: Vec<String> = (0..4)
        .map(|i| {
            engine
                .add_download(
                    server.url.clone(),
                    Some(format!("p{i}.bin")),
                    out.clone(),
                    1,
                    false,
                )
                .unwrap()
        })
        .collect();
    for id in &ids {
        engine.start_download(id.clone()).unwrap();
    }
    assert_eq!(engine.running_downloads(), 2);
    assert_eq!(status_of(&engine, &ids[2]), "queued");
    assert_eq!(status_of(&engine, &ids[3]), "queued");
    // Starting a waiting job again changes nothing (it keeps its place).
    engine.start_download(ids[3].clone()).unwrap();

    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    let mut most = 0;
    while completed.lock().unwrap().len() < 4 && std::time::Instant::now() < deadline {
        most = most.max(engine.running_downloads());
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(
        completed.lock().unwrap().len(),
        4,
        "not every download finished"
    );
    assert!(most <= 2, "{most} downloads ran at once with a limit of 2");
    assert_eq!(engine.running_downloads(), 0);
    // The waiting ones told the listeners they were queued (the app shows them as such).
    assert!(statuses
        .lock()
        .unwrap()
        .iter()
        .any(|(id, s)| id == &ids[3] && s == "queued"));
    for i in 0..4 {
        let bytes = std::fs::read(std::path::Path::new(&out).join(format!("p{i}.bin"))).unwrap();
        assert_eq!(
            to_hex(&Sha256::digest(&bytes)),
            expected,
            "p{i}.bin differs"
        );
    }
    let _ = std::fs::remove_dir_all(&tmp_dir);
}

/// yt-dlp downloads run outside the engine but count against the same limit: while one holds
/// the only slot, an engine job waits; when it lets go, the job starts and matches.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn external_runs_share_the_parallel_slots() {
    let body = fixture(128 * 1024);
    let expected = to_hex(&Sha256::digest(&body));
    let server = MockServer::start(body.clone(), Faults::default()).await;
    let (engine, tmp_dir, out) = temp_engine("df_android_external");
    let (completed, _) = counting(&engine);
    engine.set_max_parallel_downloads(1);

    assert!(engine.acquire_external_slot("ytdlp-1".into()));
    // The same run asking again keeps its slot; another run must wait.
    assert!(engine.acquire_external_slot("ytdlp-1".into()));
    assert!(!engine.acquire_external_slot("ytdlp-2".into()));
    assert_eq!(engine.running_downloads(), 1);

    let id = engine
        .add_download(
            server.url.clone(),
            Some("e.bin".into()),
            out.clone(),
            2,
            false,
        )
        .unwrap();
    engine.start_download(id.clone()).unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(status_of(&engine, &id), "queued");
    assert!(completed.lock().unwrap().is_empty());

    engine.release_external_slot("ytdlp-1".into());
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while completed.lock().unwrap().is_empty() && std::time::Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(*completed.lock().unwrap(), vec![id.clone()]);
    let bytes = std::fs::read(std::path::Path::new(&out).join("e.bin")).unwrap();
    assert_eq!(to_hex(&Sha256::digest(&bytes)), expected);
    // The slot is free again for the next video.
    assert!(engine.acquire_external_slot("ytdlp-2".into()));
    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn pause_all_drains_the_queue_before_a_slot_is_released() {
    let server = MockServer::start(fixture(4096), Faults::default()).await;
    let (engine, tmp, out) = temp_engine("df_android_pause_all");
    engine.set_max_parallel_downloads(1);
    assert!(engine.acquire_external_slot("occupied".into()));
    let mut ids = Vec::new();
    for i in 0..4 {
        let id = engine
            .add_download(
                server.url.clone(),
                Some(format!("file{i}")),
                out.clone(),
                1,
                false,
            )
            .unwrap();
        engine.start_download(id.clone()).unwrap();
        ids.push(id);
    }
    assert_eq!(engine.pause_all_downloads(), 4);
    engine.release_external_slot("occupied".into());
    assert_eq!(engine.running_downloads(), 0);
    assert_eq!(engine.pause_all_downloads(), 0);
    for id in ids {
        assert_eq!(status_of(&engine, &id), "paused");
    }
    drop(engine);
    let _ = std::fs::remove_dir_all(tmp);
}

/// A waiting job that is paused or removed leaves the line; raising the limit starts the rest
/// at once; 0 means no limit.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn waiting_jobs_can_be_paused_removed_and_released_by_a_higher_limit() {
    let body = fixture(512 * 1024);
    let server = slow_server(&body).await;
    let (engine, tmp_dir, out) = temp_engine("df_android_waiting");
    let (completed, statuses) = counting(&engine);
    engine.set_max_parallel_downloads(1);
    let ids: Vec<String> = (0..4)
        .map(|i| {
            engine
                .add_download(
                    server.url.clone(),
                    Some(format!("w{i}.bin")),
                    out.clone(),
                    1,
                    false,
                )
                .unwrap()
        })
        .collect();
    for id in &ids {
        engine.start_download(id.clone()).unwrap();
    }
    assert_eq!(engine.running_downloads(), 1);

    engine.pause_download(ids[1].clone()).unwrap();
    assert_eq!(status_of(&engine, &ids[1]), "paused");
    assert!(statuses
        .lock()
        .unwrap()
        .iter()
        .any(|(id, s)| id == &ids[1] && s == "paused"));
    engine.remove_download(ids[2].clone(), true).unwrap();

    // Raising the limit starts the one still waiting without waiting for the first to end.
    engine.set_max_parallel_downloads(0);
    assert_eq!(engine.running_downloads(), 2);

    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    while completed.lock().unwrap().len() < 2 && std::time::Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    tokio::time::sleep(Duration::from_millis(200)).await;
    let mut done = completed.lock().unwrap().clone();
    done.sort();
    let mut want = vec![ids[0].clone(), ids[3].clone()];
    want.sort();
    assert_eq!(done, want, "the paused and the removed job must not start");
    assert_eq!(status_of(&engine, &ids[1]), "paused");
    let _ = std::fs::remove_dir_all(&tmp_dir);
}

/// Waiting jobs start in the order they were asked for: with one slot each starts only after
/// the one before it ended, so they finish in that order too.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn waiting_jobs_start_in_the_order_they_were_asked_for() {
    let body = fixture(192 * 1024);
    let server = slow_server(&body).await;
    let (engine, tmp_dir, out) = temp_engine("df_android_order");
    let (completed, _) = counting(&engine);
    engine.set_max_parallel_downloads(1);
    let ids: Vec<String> = (0..3)
        .map(|i| {
            engine
                .add_download(
                    server.url.clone(),
                    Some(format!("o{i}.bin")),
                    out.clone(),
                    1,
                    false,
                )
                .unwrap()
        })
        .collect();
    for id in &ids {
        engine.start_download(id.clone()).unwrap();
    }
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    while completed.lock().unwrap().len() < 3 && std::time::Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(completed.lock().unwrap().clone(), ids);
    let _ = std::fs::remove_dir_all(&tmp_dir);
}

/// User report 2026-11-27: with a 370 KB/s limit a video downloaded at full speed (yt-dlp never
/// got the limit). User decision: never go over. Each video run gets limit / parallel downloads
/// (fixed when it starts, yt-dlp cannot change it later) and engine jobs share what is left.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn video_shares_never_push_the_total_over_the_speed_limit() {
    let body = fixture(384 * 1024);
    let expected = to_hex(&Sha256::digest(&body));
    let server = MockServer::start(body.clone(), Faults::default()).await;
    let (engine, tmp_dir, out) = temp_engine("df_android_shares");
    let (completed, _) = counting(&engine);
    engine.set_max_parallel_downloads(2);
    engine.set_global_speed_limit(256);
    assert_eq!(engine.engine_speed_limit(), 256);

    // A video takes its share; the engine keeps the rest.
    assert!(engine.acquire_external_slot("v1".into()));
    assert_eq!(engine.external_speed_limit("v1".into()), 128);
    assert_eq!(engine.engine_speed_limit(), 128);

    // An engine download beside it really stays within that rest, and matches byte for byte.
    let id = engine
        .add_download(
            server.url.clone(),
            Some("s.bin".into()),
            out.clone(),
            1,
            false,
        )
        .unwrap();
    let start = std::time::Instant::now();
    engine.start_download(id.clone()).unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    while completed.lock().unwrap().is_empty() && std::time::Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(*completed.lock().unwrap(), vec![id.clone()]);
    let kbps = 384.0 / start.elapsed().as_secs_f64();
    assert!(
        kbps <= 128.0 * 1.25,
        "engine ran at {kbps:.0} KB/s beside a 128 KB/s video, limit 256"
    );
    let bytes = std::fs::read(std::path::Path::new(&out).join("s.bin")).unwrap();
    assert_eq!(to_hex(&Sha256::digest(&bytes)), expected);

    // Every slot held by videos: the engine is held at the floor, never "0 = no limit".
    assert!(engine.acquire_external_slot("v2".into()));
    assert_eq!(engine.engine_speed_limit(), 1);

    // A video that ends gives its share back.
    engine.release_external_slot("v1".into());
    engine.release_external_slot("v2".into());
    assert_eq!(engine.engine_speed_limit(), 256);

    // A changed limit applies to the engine at once and to the next video.
    engine.set_global_speed_limit(300);
    assert_eq!(engine.engine_speed_limit(), 300);
    assert!(engine.acquire_external_slot("v3".into()));
    assert_eq!(engine.external_speed_limit("v3".into()), 150);
    assert_eq!(engine.engine_speed_limit(), 150);
    engine.release_external_slot("v3".into());

    // No limit: videos run free and so does the engine.
    engine.set_global_speed_limit(0);
    assert!(engine.acquire_external_slot("v4".into()));
    assert_eq!(engine.external_speed_limit("v4".into()), 0);
    assert_eq!(engine.engine_speed_limit(), 0);
    let _ = std::fs::remove_dir_all(&tmp_dir);
}
