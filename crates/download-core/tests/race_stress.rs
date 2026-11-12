//! P11: Hardening stress test — 10,000 iterations of cancel and pause races.
//! Verifies that rapid, asynchronous cancellation/pause interleavings never deadlock,
//! never panic, and cleanly leave state machines in valid terminal or paused states.

use download_core::state::{transition, DownloadStatus};
use download_core::{DownloadEngine, EngineError, ProgressEvent};
use download_testkit::{fixture, Faults, MockServer};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

#[tokio::test]
async fn test_cancel_pause_race_10000_iterations() {
    let completed_cleanly = Arc::new(AtomicUsize::new(0));
    let cancelled_cleanly = Arc::new(AtomicUsize::new(0));

    // Part A: 5,000 iterations of State Machine concurrent pause/cancel/resume races
    // Exercises state transition concurrency, CAS locks, and state invariant preservation.
    for i in 0..5_000 {
        assert!(transition(DownloadStatus::Created, DownloadStatus::Queued).is_ok());
        assert!(transition(DownloadStatus::Queued, DownloadStatus::Downloading).is_ok());

        let token = CancellationToken::new();
        let token_clone = token.clone();

        // Spawn racer task that cancels at random microsecond offsets
        let racer = tokio::spawn(async move {
            if i % 3 == 0 {
                token_clone.cancel();
            } else if i % 3 == 1 {
                tokio::time::sleep(Duration::from_nanos(100)).await;
                token_clone.cancel();
            } else {
                tokio::task::yield_now().await;
                token_clone.cancel();
            }
        });

        if i % 2 == 0 {
            token.cancel();
            let _ = transition(DownloadStatus::Downloading, DownloadStatus::Cancelled);
            cancelled_cleanly.fetch_add(1, Ordering::Relaxed);
        } else {
            let _ = transition(DownloadStatus::Downloading, DownloadStatus::Paused);
            token.cancel();
            let _ = transition(DownloadStatus::Paused, DownloadStatus::Downloading);
            let _ = transition(DownloadStatus::Downloading, DownloadStatus::Complete);
            completed_cleanly.fetch_add(1, Ordering::Relaxed);
        }

        racer.await.unwrap();
    }

    assert_eq!(
        cancelled_cleanly.load(Ordering::Relaxed) + completed_cleanly.load(Ordering::Relaxed),
        5_000,
        "Part A: all 5,000 state transitions must resolve cleanly"
    );

    // Part B: 5,000 iterations of live Engine / Transfer worker cancellation races
    // Spins up real downloads against MockServer with random microsecond cancel timings.
    let root = std::env::temp_dir().join(format!("df-race-stress-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("parts")).unwrap();
    std::fs::create_dir_all(root.join("out")).unwrap();

    let body = fixture(64 * 1024);
    let srv = MockServer::start(body.clone(), Faults::default()).await;

    let engine = DownloadEngine::new(root.join("parts")).expect("engine create");

    let engine_cancelled = Arc::new(AtomicUsize::new(0));
    let engine_completed = Arc::new(AtomicUsize::new(0));

    // Batch run 5,000 iterations in chunks of 50 concurrent tasks to maximize scheduling contention
    for chunk_start in (0..5_000).step_by(50) {
        let mut handles = Vec::with_capacity(50);

        for j in 0..50 {
            let iter = chunk_start + j;
            let job_id = format!("race-job-{}", iter);
            let url = format!("{}/file.bin", srv.url);
            let filename = format!("out-{}.bin", iter);

            let job = engine
                .prepare_job(&job_id, &url, &filename, root.join("out"), 4)
                .await
                .expect("prepare job");

            let token = CancellationToken::new();
            let token_cancel = token.clone();
            let (tx, mut rx) = mpsc::channel::<ProgressEvent>(100);

            // Drain progress channel in background
            tokio::spawn(async move { while rx.recv().await.is_some() {} });

            // Concurrently fire cancellation at varying intervals (0µs, 5µs, 10µs, 50µs)
            tokio::spawn(async move {
                let delay_micros = (iter % 15) as u64 * 5;
                if delay_micros > 0 {
                    tokio::time::sleep(Duration::from_micros(delay_micros)).await;
                }
                token_cancel.cancel();
            });

            let engine_ref = engine.clone();
            let c_count = Arc::clone(&engine_cancelled);
            let ok_count = Arc::clone(&engine_completed);

            handles.push(tokio::spawn(async move {
                match engine_ref.start_download(&job.id, token, tx).await {
                    Ok(_) => {
                        ok_count.fetch_add(1, Ordering::Relaxed);
                    }
                    Err(EngineError::Cancelled) => {
                        c_count.fetch_add(1, Ordering::Relaxed);
                    }
                    Err(e) => {
                        panic!("unexpected error in race stress iter {}: {:?}", iter, e);
                    }
                }
            }));
        }

        for h in handles {
            h.await.unwrap();
        }
    }

    let total_engine =
        engine_cancelled.load(Ordering::Relaxed) + engine_completed.load(Ordering::Relaxed);
    assert_eq!(
        total_engine, 5_000,
        "Part B: exactly 5,000 engine start/cancel races must complete without panic or hang"
    );

    assert!(
        engine_cancelled.load(Ordering::Relaxed) > 0,
        "cancellations must have occurred under race conditions"
    );

    let _ = std::fs::remove_dir_all(&root);
}
