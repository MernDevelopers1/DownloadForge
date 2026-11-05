use download_core::state::{transition, DownloadStatus, StateTransitionError};

#[test]
fn test_formal_lifecycle_happy_path() {
    let lifecycle = [
        DownloadStatus::Created,
        DownloadStatus::Queued,
        DownloadStatus::Probing,
        DownloadStatus::Downloading,
        DownloadStatus::RetryWait,
        DownloadStatus::Downloading,
        DownloadStatus::Assembling,
        DownloadStatus::Verifying,
        DownloadStatus::Complete,
    ];

    for window in lifecycle.windows(2) {
        let from = window[0];
        let to = window[1];
        assert!(
            transition(from, to).is_ok(),
            "Expected valid transition from {:?} to {:?}",
            from,
            to
        );
    }
}

#[test]
fn test_branching_paths_succeed() {
    // Pause / Resume cycle
    assert!(transition(DownloadStatus::Downloading, DownloadStatus::Paused).is_ok());
    assert!(transition(DownloadStatus::Paused, DownloadStatus::Queued).is_ok());
    assert!(transition(DownloadStatus::Paused, DownloadStatus::Downloading).is_ok());

    // Stop / Restart cycle
    assert!(transition(DownloadStatus::Downloading, DownloadStatus::Cancelled).is_ok());
    assert!(transition(DownloadStatus::Cancelled, DownloadStatus::Queued).is_ok());

    // Error / Retry cycle
    assert!(transition(DownloadStatus::Downloading, DownloadStatus::Error).is_ok());
    assert!(transition(DownloadStatus::Error, DownloadStatus::Queued).is_ok());

    // Removal from any non-complete / complete state
    assert!(transition(DownloadStatus::Created, DownloadStatus::Removed).is_ok());
    assert!(transition(DownloadStatus::Queued, DownloadStatus::Removed).is_ok());
    assert!(transition(DownloadStatus::Downloading, DownloadStatus::Removed).is_ok());
    assert!(transition(DownloadStatus::Complete, DownloadStatus::Removed).is_ok());
    assert!(transition(DownloadStatus::Error, DownloadStatus::Removed).is_ok());
}

#[test]
fn test_illegal_transitions_are_strictly_rejected() {
    // Complete cannot transition to downloading or assembling
    assert_eq!(
        transition(DownloadStatus::Complete, DownloadStatus::Downloading),
        Err(StateTransitionError {
            from: DownloadStatus::Complete,
            to: DownloadStatus::Downloading,
        })
    );
    assert_eq!(
        transition(DownloadStatus::Complete, DownloadStatus::Assembling),
        Err(StateTransitionError {
            from: DownloadStatus::Complete,
            to: DownloadStatus::Assembling,
        })
    );

    // Created cannot jump directly to Assembling or Complete
    assert_eq!(
        transition(DownloadStatus::Created, DownloadStatus::Assembling),
        Err(StateTransitionError {
            from: DownloadStatus::Created,
            to: DownloadStatus::Assembling,
        })
    );
    assert_eq!(
        transition(DownloadStatus::Created, DownloadStatus::Complete),
        Err(StateTransitionError {
            from: DownloadStatus::Created,
            to: DownloadStatus::Complete,
        })
    );

    // Removed cannot transition to anything
    assert_eq!(
        transition(DownloadStatus::Removed, DownloadStatus::Downloading),
        Err(StateTransitionError {
            from: DownloadStatus::Removed,
            to: DownloadStatus::Downloading,
        })
    );
}

#[test]
fn test_state_machine_fuzz_property_never_escapes_completed() {
    // Pseudo-random property driver
    let all_states = [
        DownloadStatus::Created,
        DownloadStatus::Queued,
        DownloadStatus::Probing,
        DownloadStatus::Downloading,
        DownloadStatus::RetryWait,
        DownloadStatus::Assembling,
        DownloadStatus::Verifying,
        DownloadStatus::Complete,
        DownloadStatus::Paused,
        DownloadStatus::Cancelled,
        DownloadStatus::Error,
        DownloadStatus::Removed,
    ];

    let mut current = DownloadStatus::Created;
    let mut rng_state: u64 = 0xDEADBEEFCAFEBABE;

    for _ in 0..10_000 {
        // Linear congruential generator step
        rng_state = rng_state.wrapping_mul(6364136223846793005).wrapping_add(1);
        let target_idx = ((rng_state >> 33) as usize) % all_states.len();
        let target = all_states[target_idx];

        if let Ok(()) = transition(current, target) {
            // Invariant: once complete, the job may NEVER re-enter any non-terminal active state
            if current == DownloadStatus::Complete {
                assert!(
                    target == DownloadStatus::Complete || target == DownloadStatus::Removed,
                    "Violated complete invariant: transitioned from Complete to {:?}",
                    target
                );
            }
            // Invariant: once removed, no further transitions allowed
            if current == DownloadStatus::Removed {
                assert_eq!(target, DownloadStatus::Removed);
            }
            current = target;
        }
    }
}

/// Phase 2 review: the tests above exercise `transition()` alone. This one drives the *engine*
/// with random pause/resume sequences under transient errors and connection drops, and checks
/// that every status it emits follows the state machine — the property P2-2 asked for.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn engine_event_stream_obeys_state_machine() {
    use download_core::{DownloadEngine, EngineConfig, RetryPolicy};
    use download_testkit::{fixture, sha256_hex, Faults, MockServer};
    use std::time::Duration;
    use tokio_util::sync::CancellationToken;

    // Small xorshift so the sequence is random but reproducible from the seed.
    let mut rng = 0x9e37_79b9_7f4a_7c15u64;
    let mut next = move |n: u64| {
        rng ^= rng << 13;
        rng ^= rng >> 7;
        rng ^= rng << 17;
        rng % n
    };

    let (mut saw_retry, mut saw_pause) = (false, false);
    for seed in 0..6u64 {
        let body = fixture(2 * 1024 * 1024);
        let srv = MockServer::start(
            body.clone(),
            Faults {
                throttle_per_64k: Some(Duration::from_millis(40)),
                transient: Some((503, 0, 2 + seed as usize)),
                drop_after_bytes: Some(96 * 1024),
                drop_count: 3,
                ..Default::default()
            },
        )
        .await;
        let dir = std::env::temp_dir().join(format!("df-sm-{}-{seed}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let config = EngineConfig {
            retry: RetryPolicy {
                base_delay: Duration::from_millis(20),
                max_delay: Duration::from_millis(80),
                ..Default::default()
            },
            ..Default::default()
        };
        let engine = DownloadEngine::with_config(dir.join("parts"), config).unwrap();
        let job = engine
            .prepare_job("sm", &srv.url, "f.bin", dir.join("out"), 4)
            .await
            .unwrap();

        let (tx, mut rx) = tokio::sync::mpsc::channel::<download_core::ProgressEvent>(100_000);
        let collector = tokio::spawn(async move {
            let mut v = Vec::new();
            while let Some(e) = rx.recv().await {
                v.push(e.status);
            }
            v
        });

        // A random number of start/pause cycles, then run to completion.
        let mut path = None;
        for _ in 0..(1 + next(4)) {
            let token = CancellationToken::new();
            let t2 = token.clone();
            let pause_after = Duration::from_millis(20 + next(200));
            tokio::spawn(async move {
                tokio::time::sleep(pause_after).await;
                t2.cancel();
            });
            if let Ok(p) = engine.start_download(&job.id, token, tx.clone()).await {
                path = Some(p);
                break;
            }
        }
        let path = match path {
            Some(p) => p,
            None => engine
                .start_download(&job.id, CancellationToken::new(), tx.clone())
                .await
                .expect("final run completes"),
        };
        drop(tx);

        let mut statuses = vec![DownloadStatus::Queued]; // prepare_job's state
        statuses.extend(collector.await.unwrap());
        for w in statuses.windows(2) {
            assert!(
                transition(w[0], w[1]).is_ok(),
                "seed {seed}: engine emitted illegal {:?} -> {:?} in {:?}",
                w[0],
                w[1],
                statuses
            );
        }
        saw_retry |= statuses.contains(&DownloadStatus::RetryWait);
        saw_pause |= statuses.contains(&DownloadStatus::Paused);
        assert_eq!(statuses.last(), Some(&DownloadStatus::Complete));
        assert_eq!(sha256_hex(&std::fs::read(path).unwrap()), sha256_hex(&body));
        // A complete job cannot be started again.
        let again = engine
            .start_download(
                &job.id,
                CancellationToken::new(),
                tokio::sync::mpsc::channel(8).0,
            )
            .await;
        assert!(
            matches!(again, Err(download_core::EngineError::InvalidState(_))),
            "seed {seed}: restarting a Complete job must be rejected, got {again:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
    assert!(
        saw_retry,
        "no RetryWait was exercised; the faults are too weak"
    );
    assert!(
        saw_pause,
        "no Paused was exercised; the pause timings are too late"
    );
}
