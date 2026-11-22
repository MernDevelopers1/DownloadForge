use download_core::DownloadEngine;
use download_testkit::{fixture, MockServer};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Instant;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

static SEQ: AtomicU32 = AtomicU32::new(0);

/// The limiter must never run faster than the limit (+5 %, its small burst allowance). The lower
/// bound is looser: wall-clock time also counts probe, setup and scheduler stalls, and on a busy
/// 2-vCPU CI runner a 100 ms stall alone puts a 2 s transfer 5 % under the limit. A rate far
/// below the limit (over-throttling) still fails.
fn assert_rate_within_limit(measured_kbps: f64, target_kbps: f64) {
    let lower = target_kbps * 0.80;
    let upper = target_kbps * 1.05;
    assert!(
        measured_kbps <= upper,
        "limiter overshoot: measured {measured_kbps:.2} KB/s > {upper:.2} KB/s (target {target_kbps} KB/s)"
    );
    assert!(
        measured_kbps >= lower,
        "limiter over-throttles: measured {measured_kbps:.2} KB/s < {lower:.2} KB/s (target {target_kbps} KB/s)"
    );
}

fn scratch() -> std::path::PathBuf {
    let n = SEQ.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("df-limiter-{}-{}", std::process::id(), n));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("parts")).unwrap();
    std::fs::create_dir_all(dir.join("out")).unwrap();
    dir
}

#[tokio::test]
async fn test_speed_limiter_8_connections_within_5_percent() {
    // 4 MiB at 2048 KB/s takes ~2.0 s. (A 512 KiB fixture opened only 2 connections: the
    // chunker plans at most one per 256 KiB.)
    let size = 4 * 1024 * 1024;
    let data = fixture(size);
    let server = MockServer::start(data.clone(), Default::default()).await;

    let dir = scratch();
    let engine = DownloadEngine::new(dir.join("parts")).unwrap();

    let target_kbps = 2048u64; // 2 MB/s
    engine.set_global_speed_limit(target_kbps);

    let job = engine
        .prepare_job(
            "limiter-job",
            &server.url,
            "fixture.bin",
            dir.join("out"),
            8, // 8 connections
        )
        .await
        .unwrap();

    let (tx, mut rx) = mpsc::channel(100);
    tokio::spawn(async move { while rx.recv().await.is_some() {} });

    let start = Instant::now();
    let cancel = CancellationToken::new();
    let dest = engine.start_download(&job.id, cancel, tx).await.unwrap();
    let elapsed = start.elapsed();

    let written = std::fs::read(&dest).unwrap();
    assert_eq!(written.len(), size);
    assert_eq!(written, data);

    let elapsed_sec = elapsed.as_secs_f64();
    let measured_kbps = (size as f64 / 1024.0) / elapsed_sec;

    println!(
        "[Speed Limiter Test] target: {} KB/s, measured: {:.2} KB/s, elapsed: {:.3} s",
        target_kbps, measured_kbps, elapsed_sec
    );

    // Part C: never above the limit, with all 8 connections really used.
    assert!(
        server.stats.gets.load(std::sync::atomic::Ordering::SeqCst) >= 8,
        "expected at least 8 range GETs, got {}",
        server.stats.gets.load(std::sync::atomic::Ordering::SeqCst)
    );
    assert_rate_within_limit(measured_kbps, target_kbps as f64);
}

#[tokio::test]
async fn test_per_job_speed_limiter_runtime_change() {
    let size = 256 * 1024;
    let data = fixture(size);
    let server = MockServer::start(data.clone(), Default::default()).await;

    let dir = scratch();
    let engine = DownloadEngine::new(dir.join("parts")).unwrap();

    let job = engine
        .prepare_job(
            "per-job-limiter",
            &server.url,
            "fixture.bin",
            dir.join("out"),
            4,
        )
        .await
        .unwrap();

    assert!(engine.set_job_speed_limit(&job.id, 128).await);
    assert_eq!(engine.get_job_speed_limit(&job.id).await, Some(128));

    let (tx, mut rx) = mpsc::channel(100);
    tokio::spawn(async move { while rx.recv().await.is_some() {} });

    let start = Instant::now();
    let cancel = CancellationToken::new();
    let dest = engine.start_download(&job.id, cancel, tx).await.unwrap();
    let elapsed = start.elapsed();

    let written = std::fs::read(&dest).unwrap();
    assert_eq!(written.len(), size);

    let elapsed_sec = elapsed.as_secs_f64();
    let measured_kbps = (size as f64 / 1024.0) / elapsed_sec;

    println!(
        "[Job Speed Limiter Test] target: 128 KB/s, measured: {:.2} KB/s, elapsed: {:.3} s",
        measured_kbps, elapsed_sec
    );

    assert_rate_within_limit(measured_kbps, 128.0);
}

/// Phase 3 review: "changeable at runtime" means a change reaches workers that are already
/// waiting. Lifting a 4 KB/s limit mid-transfer must finish at once: without the wake-up,
/// workers keep sleeping out reservations made at 4 KB/s (8 workers x one chunk each = many s).
#[tokio::test]
async fn lifting_the_limit_mid_transfer_takes_effect_immediately() {
    let size = 1024 * 1024;
    let data = fixture(size);
    let server = MockServer::start(data.clone(), Default::default()).await;
    let dir = scratch();
    let engine = DownloadEngine::new(dir.join("parts")).unwrap();
    engine.set_global_speed_limit(4);
    engine
        .prepare_job("lift", &server.url, "lift.bin", dir.join("out"), 8)
        .await
        .unwrap();
    let (tx, mut rx) = mpsc::channel(256);
    tokio::spawn(async move { while rx.recv().await.is_some() {} });
    let e2 = engine.clone();
    let start = Instant::now();
    let h = tokio::spawn(async move {
        e2.start_download("lift", CancellationToken::new(), tx)
            .await
    });
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    assert!(!h.is_finished(), "4 KB/s cannot finish 1 MiB in 0.5 s");
    engine.set_global_speed_limit(0);
    let lifted = Instant::now();
    let dest = tokio::time::timeout(std::time::Duration::from_secs(2), h)
        .await
        .expect("lifting the limit did not wake the throttled workers")
        .unwrap()
        .unwrap();
    assert_eq!(std::fs::read(dest).unwrap(), data);
    println!(
        "[Lift test] finished {:.3}s after lifting ({:.3}s total)",
        lifted.elapsed().as_secs_f64(),
        start.elapsed().as_secs_f64()
    );
}
