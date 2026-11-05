use download_core::engine::DownloadEngine;
use download_testkit::{fixture, sha256_hex, Faults, MockServer};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

static SEQ: AtomicU32 = AtomicU32::new(0);

fn scratch() -> std::path::PathBuf {
    let n = SEQ.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("df-host-limit-{}-{}", std::process::id(), n));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("parts")).unwrap();
    std::fs::create_dir_all(dir.join("out")).unwrap();
    dir
}

#[tokio::test]
async fn test_two_jobs_to_same_host_never_exceed_max_connections() {
    let body = fixture(2 * 1024 * 1024); // 2 MiB
    let expected_hash = sha256_hex(&body);

    let server = MockServer::start(
        body,
        Faults {
            throttle_per_64k: Some(Duration::from_millis(40)),
            ..Default::default()
        },
    )
    .await;

    let dir = scratch();
    let engine = DownloadEngine::new(dir.join("parts")).unwrap();

    // Set max connections per host to 3
    engine.set_max_connections_per_host(3);
    assert_eq!(engine.max_connections_per_host(), 3);

    // Prepare two jobs to the same host with 4 connections each (total 8 if unconstrained)
    let job1 = engine
        .prepare_job(
            "host-job-1",
            &server.url,
            "job1.bin",
            dir.join("out").join("job1.bin"),
            4,
        )
        .await
        .unwrap();

    let job2 = engine
        .prepare_job(
            "host-job-2",
            &server.url,
            "job2.bin",
            dir.join("out").join("job2.bin"),
            4,
        )
        .await
        .unwrap();

    let (tx1, mut rx1) = mpsc::channel(100);
    let (tx2, mut rx2) = mpsc::channel(100);
    tokio::spawn(async move { while let Some(_) = rx1.recv().await {} });
    tokio::spawn(async move { while let Some(_) = rx2.recv().await {} });

    let cancel = CancellationToken::new();
    let e1 = engine.clone();
    let c1 = cancel.clone();
    let id1 = job1.id.clone();
    let h1 = tokio::spawn(async move { e1.start_download(&id1, c1, tx1).await });

    let e2 = engine.clone();
    let c2 = cancel.clone();
    let id2 = job2.id.clone();
    let h2 = tokio::spawn(async move { e2.start_download(&id2, c2, tx2).await });

    let (r1, r2) = tokio::join!(h1, h2);
    let path1 = r1.unwrap().unwrap();
    let path2 = r2.unwrap().unwrap();

    let bytes1 = std::fs::read(&path1).unwrap();
    let bytes2 = std::fs::read(&path2).unwrap();
    assert_eq!(sha256_hex(&bytes1), expected_hash);
    assert_eq!(sha256_hex(&bytes2), expected_hash);

    let peak = server.stats.peak_connections.load(Ordering::SeqCst);
    println!("[Proving test] Peak simultaneous server connections: {peak} (limit: 3)");
    assert!(peak <= 3, "peak connections {peak} exceeded host limit 3");
}
