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
