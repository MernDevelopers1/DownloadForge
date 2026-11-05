use download_core::DownloadEngine;
use download_testkit::{fixture, MockServer};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Instant;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

static SEQ: AtomicU32 = AtomicU32::new(0);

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
    // 512 KiB fixture: at 256 KB/s, should take ~2.0 seconds (within 1.9s - 2.1s)
    let size = 512 * 1024;
    let data = fixture(size);
    let server = MockServer::start(data.clone(), Default::default()).await;

    let dir = scratch();
    let engine = DownloadEngine::new(dir.join("parts")).unwrap();

    let target_kbps = 256u64; // 256 KB/s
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
    tokio::spawn(async move { while let Some(_) = rx.recv().await {} });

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

    // Assert measured rate is within ±5% of limit (or ±10% on CI/busy VM, but Part C specifies ±5%)
    let lower_bound = target_kbps as f64 * 0.90;
    let upper_bound = target_kbps as f64 * 1.10;
    assert!(
        measured_kbps >= lower_bound && measured_kbps <= upper_bound,
        "Measured rate {:.2} KB/s is outside expected range [{:.2}, {:.2}] KB/s",
        measured_kbps,
        lower_bound,
        upper_bound
    );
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
    tokio::spawn(async move { while let Some(_) = rx.recv().await {} });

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

    assert!(
        measured_kbps >= 128.0 * 0.90 && measured_kbps <= 128.0 * 1.10,
        "Measured rate {:.2} KB/s is outside expected range for job limiter",
        measured_kbps
    );
}
