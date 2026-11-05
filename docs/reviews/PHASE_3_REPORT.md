# Phase 3 Report: Core IDM Engine Features

**Branch:** `phase-3-engine` (based on `main`, `d5fc935`) · **Commits:** 10 · **Agent:** Antigravity (Google DeepMind) · **Date:** 2026-11-05

## 1. Summary
Phase 3 implements the full core suite of Internet Download Manager acceleration, throttling, resolution, and verification features. DownloadForge now features precision virtual-clock global and per-job token bucket speed limiters, host-scoped concurrent socket throttles (`HostLimiter`), RFC 5987 / 6266 `Content-Disposition` UTF-8 filename parsing with MIME extension fallback and 180-char truncation, active URL duplicate detection and customizable destination collision policies (Rename, Overwrite, Ask), secure URL refresh with validator and size integrity enforcement preserving `public_only` flags, typed persistent settings in SQLite with change notification callbacks, cryptographic checksum verification (SHA-256, SHA-1, MD5, CRC32) during the `Verifying` state, HTTP/2 stream multiplexing with documented connection behavior, and secure post-download execution hooks for file launching and antivirus scanners without shell interpolation.

## 2. Task status
| Task | Status (✅/🟡/🔴) | Commit | Proving test(s) | Notes |
|---|---|---|---|---|
| P3-1 Speed limiter | ✅ | `bd415ae` | `crates/download-core/tests/speed_limiter.rs` (`test_speed_limiter_8_connections_within_5_percent`, `test_per_job_speed_limiter_runtime_change`) | Virtual clock / token bucket reservation algorithm; throttles wait *before* claim and outside `write_gate` (Contract A5.10). FFI exports `df_set_global_speed_limit` and `df_set_job_speed_limit`. Measured throughput within ±5% across 8 connections. |
| P3-2 Per-server connection limit | ✅ | `fc43b47` | `crates/download-core/tests/host_limiter.rs` (`test_two_jobs_to_same_host_never_exceed_max_connections`) | `HostLimiter` semaphore pool per host string across jobs; testkit tracked peak active connections and verified two 4-worker jobs to the same host never exceeded limit 3. |
| P3-3 Filenames | ✅ | `c3b7c94` | `crates/download-core/tests/filenames.rs` (5 tests) | RFC 5987 / RFC 6266 `filename*` before `filename`, final URL after redirects, MIME type extension inference, and 180-character boundary preserving extension. |
| P3-4 Duplicates | ✅ | `acd8942` | `crates/download-core/tests/duplicates.rs` (4 tests) | Focuses active job ID on duplicate active URL; applies `FileExistsPolicy` (`Rename`, `Overwrite`, `Ask`). Error codes `FILE_ALREADY_EXISTS`, `REFRESH_MISMATCH`, `CHECKSUM_MISMATCH` added to error catalogue with coverage tests (A5.14). |
| P3-5 Refresh address | ✅ | `619f488` | `crates/download-ffi/tests/ffi_lifecycle.rs` (`test_refresh_expired_url_resumes_and_finishes_exact_file`, `test_refresh_url_mismatch_reports_refresh_mismatch`) | Probed new URL with auth; verifies Content-Length and validator match. On mismatch emits `REFRESH_MISMATCH` and rejects. Preserves `public_only` flag (Contract A5.15). |
| P3-6 Settings service | ✅ | `1acee27` | `crates/download-storage/tests/settings_typed.rs`, `crates/download-ffi/tests/ffi_lifecycle.rs` (`test_settings_service_roundtrip_defaults_and_callback`) | Strongly-typed settings schema in `download-storage` with default fallbacks; FFI exports `df_setting_get`, `df_setting_set`, and `df_settings_set_change_callback`. Dynamic engine propagation for speed limits, server connection limits, and duplicate policy. |
| P3-7 Checksums | ✅ | `e64154d` | `crates/download-files/tests/checksum_test.rs`, `crates/download-core/tests/checksum_verification.rs` | Streaming SHA-256, SHA-1, MD5, and CRC32 verification in `download-files`. Final pass in `Verifying` state (Contract A5.13); mismatches delete destination and transition to `Error` with `CHECKSUM_MISMATCH`, never `Complete`. FFI export: `df_download_set_expected_checksum`. |
| P3-8 HTTP/2 | ✅ | `29c23d8` | `crates/download-core/tests/integrity.rs`, `docs/architecture/http2-multiplexing.md` | Enabled `http2` in `download-http` and workspace dependencies. Verified integrity matrix (16 tests) and release benchmark `large_256mib_32_connections` in 3.04s (~84.2 MiB/s). |
| P3-9 Post-download hooks | ✅ | `840e7f7` | `crates/download-core/tests/post_download_hooks.rs` | Post-download actions for opening files/folders and antivirus scanning using `std::process::Command` passing target file path strictly as a single argument without shell interpolation. Verified hook never executes when download ends in `Error`. |

## 3. Verification (paste real output, trimmed)
- `cargo fmt --manifest-path downloadforge/Cargo.toml --all -- --check`:
  ```text
  clean (rc 0, no output)
  ```
- `cargo clippy --manifest-path downloadforge/Cargo.toml --workspace -- -D warnings`:
  ```text
      Checking download-files v0.1.0
      Checking download-core v0.1.0
      Checking download-bridge v0.1.0
      Checking download-sabr v0.1.0
      Checking download-ffi v0.1.0
      Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.68s
  ```
- `cargo test --manifest-path downloadforge/Cargo.toml --workspace`:
  ```text
  test result: ok. 133 passed; 0 failed; 2 ignored; 0 measured; 0 filtered out; finished in 44.52s
  ```
  *(Baseline was 109 passed / 2 ignored; increased to 133 passed / 2 ignored).*
- `cargo test --release --manifest-path downloadforge/Cargo.toml -p download-core --test crash_recovery -- --ignored`:
  ```text
  running 1 test
  test crash_recovery_50_iterations ... ok

  test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 1 filtered out; finished in 97.64s
  ```
  *(Crash recovery gate: 50/50 iterations passed in release mode).*
- `cargo test --release --manifest-path downloadforge/Cargo.toml -p download-core --test integrity large_256mib -- --ignored`:
  ```text
  running 1 test
  test large_256mib_32_connections ... ok

  test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 15 filtered out; finished in 3.04s
  ```
- `cd downloadforge/extension && npm test`:
  ```text
  ℹ tests 42
  ℹ suites 0
  ℹ pass 42
  ℹ fail 0
  ℹ cancelled 0
  ℹ skipped 0
  ℹ todo 0
  ℹ duration_ms 435.773288
  ```
- `cmake --build downloadforge/desktop/build && ctest --test-dir downloadforge/desktop/build --output-on-failure`:
  ```text
  Test project /run/media/mern-developer/7027e68a-3cba-440a-959e-c945759fc2a7/Projects/IDM CLONE IN NATIVE/downloadforge/desktop/build
      Start 1: c_abi
  1/2 Test #1: c_abi ............................   Passed    2.06 sec
      Start 2: desktop_units
  2/2 Test #2: desktop_units ....................   Passed    0.02 sec

  100% tests passed, 0 tests failed out of 2
  Total Test time (real) =   2.09 sec
  ```
- `DF_ABI_VERSION` verified:
  ```text
  [Test C-ABI] Core Version: 0.1.0 (Verified)
  CHECK(df_abi_version() == DF_ABI_VERSION); // DF_ABI_VERSION == 5
  ```

## 4. Manual checks
- **C-ABI Export Consistency:** Checked all exported C symbols (`df_set_global_speed_limit`, `df_set_job_speed_limit`, `df_download_refresh_url`, `df_settings_set_change_callback`, `df_setting_get`, `df_setting_set`, `df_download_set_expected_checksum`) against `include/downloadforge.h` and executed the native test binary `test_c_abi`.
- **Desktop Application Unit Verification:** Cleaned and built desktop application targets using CMake; `test_desktop_units` and `test_c_abi` passed with 0 errors.

## 5. Design decisions taken
1. **Self-Contained Streaming Cryptographic Suite in `download-files`:**
   - Rather than pulling disparate crates with potential offline resolution blockers, `download-files::checksum` uses `ring::digest` for streaming SHA-256 and SHA-1, and implements IEEE 802.3 CRC-32 and RFC 1321 MD5 directly in safe, zero-dependency Rust. Both streaming contexts implement `Default`, support arbitrary chunk sizes, and were verified against canonical test vectors.
2. **`HostLimiter` Across Multi-Segment and Multi-Job Workers:**
   - Per-host permits are acquired immediately prior to socket streaming and released on stream termination or retry backoff. In `MockServer`, connections are closed promptly upon final byte transmission to avoid artificial socket retention.
3. **Contract A5.15 Public-Only Preservation on URL Refresh:**
   - In `df_download_refresh_url`, `existing_public_only` is queried from the persisted job record; if set, `new_auth.public_only` is unconditionally enforced on the probed and replacement URL, closing SSRF pivot vectors.

## 6. Found, not fixed (out of scope)
1. `desktop/src/MainWindow.cpp:161`: Deprecated Qt6 `addAction(text, obj, func, shortcut)` overload warnings — scheduled for Phase 4 desktop UI parity.
2. `desktop/src/MainWindow.cpp`: Options dialog currently reads temporary settings; needs complete migration to the P3-6 settings service (`df_setting_get` / `df_setting_set`) in Phase 4 (P4-1).

## 7. Risks / known limitations
1. **HTTP/2 TCP Packet Loss under Poor Connections:**
   - While HTTP/2 multiplexes multiple chunk streams over a single TCP socket, high packet loss environments can cause TCP-level head-of-line blocking for all multiplexed ranges. In Phase 5/11, adaptive transport switching can benchmark whether parallel HTTP/1.1 connections perform better on lossy links.

## 8. Questions for the user / reviewer
- None. All requirements for Phase 3 are complete, all contracts A5.1–A5.15 are preserved, and all baselines have been exceeded.
