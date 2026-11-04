//! P0-T3: pause / resume / failure lifecycle tests.

use download_core::{
    DownloadEngine, DownloadStatus, EngineConfig, EngineError, ProgressEvent, RetryPolicy,
};
use download_testkit::{fixture, sha256_hex, Faults, MockServer};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::time::Duration;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("df-lifecycle-{}-{}", std::process::id(), name));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("parts")).unwrap();
    std::fs::create_dir_all(dir.join("out")).unwrap();
    dir
}

fn drain() -> (
    mpsc::Sender<ProgressEvent>,
    tokio::task::JoinHandle<Vec<ProgressEvent>>,
) {
    let (tx, mut rx) = mpsc::channel(10_000);
    let h = tokio::spawn(async move {
        let mut v = Vec::new();
        while let Some(e) = rx.recv().await {
            v.push(e);
        }
        v
    });
    (tx, h)
}

/// Pause several times mid-transfer, then let it finish: output must be exact and the bytes
/// fetched from the server must show that resume continued instead of restarting.
#[tokio::test]
async fn pause_resume_cycles_are_byte_exact() {
    // 8 connections × 64 KiB / 100 ms ≈ 5 MiB/s, so 12 MiB needs ~2.5 s: four 250 ms runs cannot finish it.
    let size = 12 * 1024 * 1024;
    let body = fixture(size);
    let srv = MockServer::start(
        body.clone(),
        Faults {
            throttle_per_64k: Some(Duration::from_millis(100)),
            ..Default::default()
        },
    )
    .await;
    let dir = scratch("cycles");
    let engine = DownloadEngine::new(dir.join("parts")).unwrap();
    let job = engine
        .prepare_job("cyc", &srv.url, "f.bin", dir.join("out"), 8)
        .await
        .unwrap();

    let mut last_downloaded = 0;
    for cycle in 0..4 {
        let token = CancellationToken::new();
        let (tx, events) = drain();
        let t2 = token.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(250)).await;
            t2.cancel();
        });
        let res = engine.start_download(&job.id, token, tx).await;
        assert!(
            matches!(res, Err(EngineError::Cancelled)),
            "cycle {cycle}: expected pause, got {res:?}"
        );
        let events = events.await.unwrap();
        let paused = events.last().unwrap();
        assert_eq!(paused.status, DownloadStatus::Paused);
        assert!(
            paused.downloaded_bytes >= last_downloaded,
            "progress must never go backwards"
        );
        last_downloaded = paused.downloaded_bytes;
    }
    assert!(last_downloaded > 0);

    let (tx, events) = drain();
    let path = engine
        .start_download(&job.id, CancellationToken::new(), tx)
        .await
        .unwrap();
    assert_eq!(
        events.await.unwrap().last().unwrap().status,
        DownloadStatus::Complete
    );
    assert_eq!(
        sha256_hex(&std::fs::read(&path).unwrap()),
        sha256_hex(&body)
    );

    let served = srv.stats.body_bytes.load(Ordering::SeqCst);
    assert!(
        served < (size as u64) * 3 / 2,
        "resume re-downloaded too much: served {served} for {size}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A failed transfer must emit Error (never Complete) and keep its progress for a later retry.
#[tokio::test]
async fn failure_emits_error_not_complete() {
    let body = fixture(2 * 1024 * 1024);
    let srv = MockServer::start(body.clone(), Faults::default()).await;
    let dir = scratch("fail");
    let fast_retry = RetryPolicy {
        max_attempts: 3,
        base_delay: Duration::from_millis(20),
        ..Default::default()
    };
    let engine = DownloadEngine::with_config(
        dir.join("parts"),
        EngineConfig {
            retry: fast_retry,
            ..Default::default()
        },
    )
    .unwrap();
    let job = engine
        .prepare_job("fail", &srv.url, "f.bin", dir.join("out"), 4)
        .await
        .unwrap();
    drop(srv); // server disappears after the probe

    let (tx, events) = drain();
    let res = tokio::time::timeout(
        Duration::from_secs(120),
        engine.start_download(&job.id, CancellationToken::new(), tx),
    )
    .await
    .unwrap();
    let err = res.expect_err("must fail when the server is gone");
    assert!(
        err.code().starts_with("NET"),
        "unexpected code {}",
        err.code()
    );
    let events = events.await.unwrap();
    assert!(events.iter().all(|e| e.status != DownloadStatus::Complete));
    assert_eq!(events.last().unwrap().status, DownloadStatus::Error);
    assert_eq!(
        engine.get_job("fail").await.unwrap().status,
        DownloadStatus::Error
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// An unwritable destination is an I/O error, not a silent success.
#[cfg(unix)]
#[tokio::test]
async fn unwritable_destination_is_an_error() {
    use std::os::unix::fs::PermissionsExt;
    let body = fixture(300 * 1024);
    let srv = MockServer::start(body, Faults::default()).await;
    let dir = scratch("ro");
    let out = dir.join("out");
    std::fs::set_permissions(&out, std::fs::Permissions::from_mode(0o500)).unwrap();
    let engine = DownloadEngine::new(dir.join("parts")).unwrap();
    let job = engine
        .prepare_job("ro", &srv.url, "f.bin", out.clone(), 2)
        .await
        .unwrap();
    let (tx, events) = drain();
    let res = engine
        .start_download(&job.id, CancellationToken::new(), tx)
        .await;
    std::fs::set_permissions(&out, std::fs::Permissions::from_mode(0o700)).unwrap();
    let err = res.expect_err("read-only destination must fail");
    assert!(
        err.code().starts_with("IO"),
        "unexpected code {}",
        err.code()
    );
    assert!(events
        .await
        .unwrap()
        .iter()
        .all(|e| e.status != DownloadStatus::Complete));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Speed must reflect this session only (resumed bytes excluded) and must be throttled.
#[tokio::test]
async fn progress_events_are_throttled_and_speed_is_sane() {
    let size = 4 * 1024 * 1024;
    let body = fixture(size);
    // ~64 KiB / 10 ms per connection
    let srv = MockServer::start(
        body,
        Faults {
            throttle_per_64k: Some(Duration::from_millis(10)),
            ..Default::default()
        },
    )
    .await;
    let dir = scratch("speed");
    let engine = DownloadEngine::new(dir.join("parts")).unwrap();
    let job = engine
        .prepare_job("spd", &srv.url, "f.bin", dir.join("out"), 4)
        .await
        .unwrap();
    let (tx, events) = drain();
    let started = std::time::Instant::now();
    engine
        .start_download(&job.id, CancellationToken::new(), tx)
        .await
        .unwrap();
    let elapsed = started.elapsed().as_secs_f64();
    let events = events.await.unwrap();
    let downloading: Vec<_> = events
        .iter()
        .filter(|e| e.status == DownloadStatus::Downloading)
        .collect();
    let max_expected = (elapsed / 0.2).ceil() as usize + 2;
    assert!(
        downloading.len() <= max_expected,
        "{} events in {elapsed:.2}s",
        downloading.len()
    );
    let avg = size as f64 / elapsed;
    let peak = downloading
        .iter()
        .map(|e| e.speed_bytes_per_sec)
        .max()
        .unwrap_or(0) as f64;
    assert!(
        peak < avg * 4.0,
        "reported peak {peak} vs real average {avg}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// P0-F4: a browser-originated job (public_only) may not reach loopback/private addresses.
#[tokio::test]
async fn browser_jobs_cannot_reach_local_network() {
    let srv = MockServer::start(fixture(1024), Faults::default()).await;
    let dir = scratch("ssrf");
    let engine = DownloadEngine::new(dir.join("parts")).unwrap();
    let auth = download_http::RequestAuth {
        public_only: true,
        ..Default::default()
    };
    let err = engine
        .prepare_job_with_auth("ssrf", &srv.url, "f.bin", dir.join("out"), 4, Some(auth))
        .await
        .expect_err("loopback must be blocked for browser jobs");
    assert_eq!(err.code(), "POLICY_BLOCKED");
    for url in [
        "http://localhost:1/x",
        "http://169.254.169.254/latest",
        "http://[::1]/x",
        "http://192.168.1.1/",
    ] {
        let auth = download_http::RequestAuth {
            public_only: true,
            ..Default::default()
        };
        let err = engine
            .prepare_job_with_auth("ssrf2", url, "f.bin", dir.join("out"), 1, Some(auth))
            .await
            .unwrap_err();
        assert_eq!(err.code(), "POLICY_BLOCKED", "{url}");
    }
    // Manual (non-browser) jobs may still use the LAN.
    assert!(engine
        .prepare_job("lan", &srv.url, "f.bin", dir.join("out"), 4)
        .await
        .is_ok());
    let _ = std::fs::remove_dir_all(&dir);
}
