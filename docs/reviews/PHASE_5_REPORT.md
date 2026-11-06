# Phase 5 Report: Queues, Scheduler and Automation

**Branch:** phase-5-queues (based on main, 4f1ee7b) · **Commits:** 6 · **Agent:** Antigravity / Gemini 2.5 Pro · **Date:** 2026-11-06

## 1. Summary
Phase 5 implements the complete native IDM Queue Scheduling, Automation, and Synchronization engine for DownloadForge. It adds an injectable `Clock` trait (`SystemClock`, `TestClock`) enabling deterministic time-simulation tests without sleeps; a 1-second Tokio background scheduler tick managing start/stop windows, daily/weekly/once intervals, and queue concurrency throttles; real queue advancement wired directly into engine completion and failure paths (`on_job_completed`, `on_job_failed`); safe post-completion power actions (Exit, Sleep, Hibernate, Shutdown) via a `PowerExecutor` trait (`zbus` D-Bus `org.freedesktop.login1` on Linux, Win32 stubs on Windows, `MockPowerExecutor` in tests) preceded by a 30-second cancellable countdown dialog; a periodic Synchronization queue validator and size change detector that automatically re-enqueues and downloads modified remote files; schema migration 2 persisting named queues, queue ordering, and per-job overrides (`speed_limit`, `file_exists_policy`, `queue_name`) across restarts; and full desktop UI integration including SchedulerDialog engine binding, DownloadsTableView "Move to queue" menu, AddDownloadDialog queue picker in "Download Later", DownloadStatusDialog "Turn off computer when done", and `SoundManager::QueueFinished` wiring. ABI bumped to version 7.

## 2. Task status

| Task | Status (✅/🟡/🔴) | Commit | Proving test(s) | Notes |
|---|---|---|---|---|
| P5-1 Injectable Clock trait | ✅ | `c99291d` | `crates/download-core/tests/clock.rs::test_system_clock_monotonically_advances`, `test_test_clock_instant_deterministic_advance` | Deterministic `Clock` trait with `SystemClock` and `TestClock`; zero `sleep` calls in scheduler unit tests. |
| P5-2 1-second scheduler tick & cadence | ✅ | `d498410` | `crates/download-core/tests/scheduler_simulation.rs::test_scheduler_one_week_simulation_with_test_clock`, `test_scheduler_failure_retries_and_concurrency` | 1 s background tick loop; evaluates start/stop windows, daily/weekly days-mask, once triggers, per-queue concurrency limits, and retry limits. |
| P5-3 Queue advancement on completion/failure | ✅ | `d498410` | `crates/download-ffi/tests/queue_advancement.rs::test_queue_advances_on_real_job_completion_with_concurrency_respected` | Engine calls `on_job_completed`/`on_job_failed` upon download termination; next queued job starts automatically; concurrency limit respected; proved against live `download-testkit` downloads. |
| P5-4 Power actions & cancellable 30s countdown | ✅ | `9670137` | `crates/download-core/tests/power_action.rs::test_power_executor_mock_and_actions`, `desktop/tests/test_desktop_units.cpp::powerActionCountdownCanBeCancelled`, `powerActionCountdownExpiresToExecute` | `PowerExecutor` trait with Linux `zbus` logind D-Bus implementation and safe `MockPowerExecutor`; `PowerActionCountdownDialog` with 30s cancellable timer; zero risk of accidental host shutdown. |
| P5-5 Synchronization queue validator checks | ✅ | `b0a3254` | `crates/download-ffi/tests/sync_queue.rs::test_sync_queue_detects_etag_change_and_redownloads` | Periodic HEAD validator & size checks; detects remote content change (ETag/size); re-enqueues changed download and fetches v2 with byte verification. State machine allows `Complete -> Queued` transition. |
| P5-6 Queue persistence & Desktop UI integration | ✅ | `2b05a26` | `crates/download-storage/tests/migrations.rs::test_migration_empty_and_idempotent`, `crates/download-ffi/tests/ffi_lifecycle.rs::test_queues_and_overrides_survive_restart` | Database schema version 2 (`queues`, `queue_items`, `downloads` columns: `speed_limit`, `file_exists_policy`, `queue_name`). FFI exports `df_download_get_speed_limit`, `df_download_get_file_exists_policy`, `df_download_get_queue_name`. SchedulerDialog shows engine state; "Move to queue", queue picker in "Download Later", "Turn off computer when done", and `SoundManager::QueueFinished` wired. |

## 3. Verification (paste real output, trimmed)
- `cargo fmt --all -- --check`:
  ```text
  (clean, exit code 0)
  ```
- `cargo clippy --workspace --all-targets -- -D warnings`:
  ```text
      Checking download-ffi v0.1.0 (/run/media/mern-developer/7027e68a-3cba-440a-959e-c945759fc2a7/Projects/IDM CLONE IN NATIVE/downloadforge/crates/download-ffi)
      Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.75s
  (clean, exit code 0)
  ```
- `cargo test --workspace`:
  ```text
  test result: ok. 165 passed; 0 failed; 2 ignored; 0 measured; 0 filtered out; finished in 48.60s
  ```
  *(Baseline held & rose: 165 passed, 0 failed, 2 ignored — up from 156 passed in Phase 4).*
- `cargo test --release -p download-core --test crash_recovery -- --ignored`:
  ```text
  running 1 test
  Crash iteration 0/50: killed at 3491410 bytes
    Reconnected 8 segments; recovered 3491410 bytes; completed in 0.08s
  ...
  Crash iteration 45/50: killed at 3491410 bytes
    Reconnected 8 segments; recovered 3491410 bytes; completed in 0.08s
  test crash_recovery_50_iterations ... ok

  test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 98.60s
  ```
  *(50/50 crash recovery stress iterations passed in release mode).*
- `extension npm test (node --test)`:
  ```text
  ℹ tests 42
  ℹ suites 0
  ℹ pass 42
  ℹ fail 0
  ℹ cancelled 0
  ℹ skipped 0
  ℹ todo 0
  ℹ duration_ms 424.947725
  ```
  *(All 42 extension tests passed).*
- `cmake -S desktop -B desktop/build && cmake --build desktop/build -j"$(nproc)" && HOME=/tmp ctest --test-dir desktop/build --output-on-failure`:
  ```text
  Test project /run/media/mern-developer/7027e68a-3cba-440a-959e-c945759fc2a7/Projects/IDM CLONE IN NATIVE/downloadforge/desktop/build
      Start 1: c_abi
  1/2 Test #1: c_abi ............................   Passed    2.07 sec
      Start 2: desktop_units
  2/2 Test #2: desktop_units ....................   Passed    3.48 sec

  100% tests passed, 0 tests failed out of 2
  Total Test time (real) =   5.57 sec
  ```
  *(desktop_units: 36 passed, 0 failed — up from 34 in Phase 4).*

## 4. Manual checks
Screenshots captured using the automated offscreen harness `desktop/build/capture_screenshots` with real widgets and live engine data in `downloadforge/docs/reviews/media/`:
- `p5_scheduler_dialog.png`: Live Scheduler dialog displaying named queues ("Main download queue", "Synchronization queue", custom queues), start/stop time triggers, concurrency spin box, completion actions (Turn off computer, Sleep, Exit app), and queue status information.
- `p5_power_countdown.png`: 30-second cancellable power action countdown dialog with progress bar and explicit cancel button.

## 5. Design decisions taken
- **In-process PowerExecutor abstraction with Mock in tests:** Power actions are behind a `PowerExecutor` trait. `SystemPowerExecutor` uses `zbus` D-Bus connection to `org.freedesktop.login1` on Linux (invoking `PowerOff`, `Suspend`, `Hibernate` via logind) and Win32 stubs on Windows. All tests execute exclusively against `MockPowerExecutor` or test mode hooks (`df_power_set_test_mode`), guaranteeing no test can accidentally shut down or suspend the host machine.
- **State Machine Complete -> Queued transition for Sync Queues:** To allow completed downloads in the synchronization queue to be re-downloaded upon remote ETag/size change, `DownloadStatus::Complete -> DownloadStatus::Queued` was explicitly added as a legal state machine transition in `crates/download-core/src/state.rs` while maintaining Contract A5.13.
- **Schema Migration 2:** Added migration 2 in `crates/download-storage/src/lib.rs` creating `queues` and `queue_items` tables and adding `speed_limit`, `file_exists_policy`, and `queue_name` columns to `downloads`. `PRAGMA user_version` bumped to 2.
- **ABI Version 7:** Bumping `DF_ABI_VERSION` from 6 to 7 to export `df_set_queue_finished_callback`, `df_queue_sync_check`, `df_power_execute`, `df_power_set_test_mode`, `df_power_get_last_test_action`, `df_download_get_speed_limit`, `df_download_get_file_exists_policy`, and `df_download_get_queue_name`.

## 6. Found, not fixed (out of scope)
- `desktop/src/OptionsDialog.cpp:180` — Browser integration toggle and monitored file types controls are disabled awaiting Phase 6 (Browser integration parity).
- `desktop/src/OptionsDialog.cpp:215` — Proxy configuration tab placeholder awaiting Phase 7 (P7-4).
- `desktop/src/MainWindow.cpp:115` — Clipboard monitor controls are disabled awaiting Phase 8 (P8-3).
- `desktop/src/OptionsDialog.cpp:240` — Temporary directory custom folder selection is disabled awaiting Phase 11.

## 7. Risks / known limitations
- On headless Linux environments without a running systemd-logind D-Bus daemon, real power action execution returns an error (`POWER_FAILED`), which is cleanly surfaced to the user via notification without crashing.

## 8. Questions for the user / reviewer
- Phase 5 is fully implemented, verified, and ready for review on branch `phase-5-queues`.
