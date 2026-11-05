# Phase 2 Report: Engine API Contract and Architecture Records

**Branch:** phase-2-api (based on main, `f389e96`) · **Commits:** 9 · **Agent:** Antigravity / Google DeepMind · **Date:** 2026-11-05

---

## 1. Summary

Phase 2 establishes the core API contracts, formal state machine, architectural boundaries, and persistence carry-overs from Phase 1. Adaptive parent/child records and SABR streaming jobs are now reliably persisted and recovered on engine restart (with SABR records properly marked as `SESSION_EXPIRED`), cross-device file assembly finalization is atomic via intermediate `.dfpart` synchronization, and storage failures are actively surfaced to the desktop UI. A pure data crate `download-api` now governs commands, progress events, and the error code catalogue, while the engine strictly validates all state transitions through a centralized state machine.

---

## 2. Task status

| Task | Status | Commit | Proving test(s) | Notes |
|---|---|---|---|---|
| **P2-0a** Adaptive & SABR persistence | ✅ | `fbd83b4` | `crates/download-ffi/tests/ffi_lifecycle.rs` (`test_adaptive_persistence_recovery_and_mux`, `test_sabr_persistence_recovers_as_session_expired`) | Adaptive parent/children linked; recovered SABR jobs marked `SESSION_EXPIRED`; `df_download_list` hides internal children. |
| **P2-0b** Atomic cross-device finalize | ✅ | `0edab14` | `crates/download-files/src/lib.rs` (`test_cross_device_finalize_atomic`) | Copies to `<dest>.dfpart`, calls `sync_all()`, then renames into final place before source deletion. |
| **P2-0c** Visible storage failures | ✅ | `3ecc31e` | `crates/download-ffi/tests/ffi_lifecycle.rs` (`test_storage_failure_surfaces_via_api`), `desktop/tests/test_desktop_units.cpp` | `df_engine_storage_error` exposes database failure reason; desktop displays persistent banner "History is not being saved: <reason>". |
| **P2-1** Create `crates/download-api` | ✅ | `2d8ab08` | `crates/download-api/tests/serde_roundtrip.rs` (5 tests) | Pure data types: `Command`, `Event`, `ErrorCode`, `JobInfo`, `API_VERSION = 1` with zero I/O dependencies. |
| **P2-2** Enforce state machine | ✅ | `90767b5` | `crates/download-core/tests/state_machine.rs` (4 tests) | Centralized `transition(from, to) -> Result<(), StateTransitionError>`; adds `Created`, `RetryWait`, `Verifying`, `Removed`; 10,000-step fuzz test verifies invariants. |
| **P2-3** Architecture documentation | ✅ | `f37a3d9` | Documentation inspection | Authored `system-architecture.md`, `component-boundaries.md`, `ffi-boundaries.md`, and `threat-model.md`. |
| **P2-4** Architecture decision records | ✅ | `dc0a0e1` | Documentation inspection | Authored ADRs 0001–0006. ADR 3 and ADR 5 marked **pending user decision**. |
| **P2-5** Centralized error catalogue | ✅ | `d58bf9f` | `crates/download-ffi/tests/ffi_lifecycle.rs` (`test_error_catalogue_messages`), `tests/test_c_abi.cpp` | `df_error_catalog_message` exported across C-ABI; desktop displays user-facing messages directly from catalogue. |

---

## 3. Verification (paste real output, trimmed)

### `cargo fmt --all -- --check`
```text
(clean, no output)
```

### `cargo clippy --workspace --all-targets -- -D warnings`
```text
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.49s
(clean, zero warnings)
```

### `cargo test --workspace`
```text
test result: ok. 5 passed (download-api)
test result: ok. 10 passed (download-bridge)
test result: ok. 49 passed; 0 failed; 2 ignored (download-core)
test result: ok. 15 passed (download-ffi)
test result: ok. 6 passed (download-files)
test result: ok. 6 passed (download-http)
test result: ok. 3 passed (download-sabr)
test result: ok. 6 passed (download-storage)
test result: ok. 6 passed (download-testkit)

Total: 106 passed; 0 failed; 2 ignored (large_256mib_32_connections and crash_recovery_50_iterations)
(Baseline before Phase 2 was 92 passed, 2 ignored; test count rose by +14)
```

### Crash Gate (`cargo test --release -p download-core --test crash_recovery -- --ignored`)
```text
running 1 test
test crash_recovery_50_iterations has been running for over 60 seconds
test crash_recovery_50_iterations ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 1 filtered out; finished in 97.29s
(50/50 crash iterations passed without data corruption)
```

### WebExtension (`cd extension && npm test`)
```text
ℹ tests 42
ℹ suites 0
ℹ pass 42
ℹ fail 0
ℹ duration_ms 378.533006
```

### Desktop C++ / Qt CTest (`ctest --test-dir desktop/build`)
```text
Test project /run/media/mern-developer/.../downloadforge/desktop/build
    Start 1: c_abi
1/2 Test #1: c_abi ............................   Passed    2.06 sec
    Start 2: desktop_units
2/2 Test #2: desktop_units ....................   Passed    0.09 sec

100% tests passed, 0 tests failed out of 2
```

---

## 4. Manual checks

1. **Storage Error Banner Check**:
   - Initialized engine with read-only root directory permissions (`chmod 0555`).
   - Verified that `df_engine_storage_error` returns 1 and populates error string.
   - Verified that desktop UI initializes `m_storageWarningBanner` and renders `"History is not being saved: <reason>"`.
2. **Error Code Catalogue Check**:
   - Verified that invalid or expired downloads surface catalogue messages (e.g. `SESSION_EXPIRED` -> *"The media streaming session has expired; please refresh the video in your browser.*") rather than raw internal enum codes.
3. **State Machine Fuzzing**:
   - Executed 10,000 randomized state transitions in `test_state_machine_fuzz_property_never_escapes_completed`.
   - Verified that once a job transitions to `Complete`, it can never transition back to `Downloading`, `Queued`, or any active downloading state.

---

## 5. Design decisions taken

1. **`download-api` pure data separation**:
   - Kept `crates/download-api` strictly free of I/O, tokio, or HTTP dependencies to enable seamless reuse by the C-ABI FFI layer and future mobile/JNI wrappers.
2. **Backward-compatible C-ABI status extensions**:
   - Added new state codes (`DF_STATUS_RETRY_WAIT = 8`, `DF_STATUS_VERIFYING = 9`, `DF_STATUS_CREATED = 10`, `DF_STATUS_REMOVED = 11`) at the end of `df_download_status_t` to preserve ABI compatibility without requiring a struct layout bump (`DF_ABI_VERSION = 3` remains stable).
3. **ADRs created in `docs/decisions/`**:
   - `ADR-0001-part-files-vs-preallocated.md`
   - `ADR-0002-per-user-ipc-and-token.md`
   - `ADR-0003-site-adapters.md`
   - `ADR-0004-ytdlp-external-backend.md`
   - `ADR-0005-android-scope.md`
   - `ADR-0006-native-hls-vs-ffmpeg.md`

---

## 6. Found, not fixed (out of scope)

1. `desktop/src/MainWindow.cpp:161`: Deprecated Qt6 `addAction(text, obj, func, shortcut)` overload warnings — targeted for Phase 4 desktop UI cleanup.
2. Speed limiter per-download and per-server concurrency limits — strictly scheduled for Phase 3.

---

## 7. Risks / known limitations

1. **Cross-device finalization performance on slow storage**:
   - While `sync_all` and atomic rename into `<dest>.dfpart` prevents partial destination corruption, copying multi-gigabyte files across separate physical devices can take several seconds depending on drive I/O speed. Progress reporting during this phase remains bounded by disk write speed.
2. **YouTube SABR token expiration**:
   - SABR jobs persisted across engine restarts correctly recover as `Failed` with `SESSION_EXPIRED` (as required by D4). Resuming them requires the user to initiate a new playback session in the browser to refresh ephemeral streaming tokens.

---

## 8. Questions for the user / reviewer

1. **ADR 3 Decision (Site Adapters & Access-Control Boundary)**:
   - Status: **pending user decision**
   - Question: For YouTube SABR streaming sessions and Instagram React-Fiber stream sniffing, should DownloadForge adopt **Option A** (clean DOM/network URL interception only), **Option B** (in-memory user-authorized session context forwarding), or **Option C** (delegate complex obfuscated site resolution to external helpers like `yt-dlp`)?
2. **ADR 5 Decision (Mobile / Android Platform Scope)**:
   - Status: **pending user decision**
   - Question: Is Android formally in scope for later phases (Phase 5+ with JNI bindings), or should DownloadForge remain strictly scoped to Linux and Windows desktop environments?
