# DownloadForge: Master Implementation Plan (Phase by Phase)

> Historical snapshot. Paths beginning with `downloadforge/` refer to this repository. Check [current instructions](../../AGENTS.md) and [phase reports](../reviews/) before acting on earlier findings.

**Version:** 2.0 · **Date:** 2026-11-04 · **Baseline commit:** `downloadforge@d8681c5`
**Replaces:** the "Future Phases" section of [PROJECT_STATUS_AND_ROADMAP.md](../../PROJECT_STATUS_AND_ROADMAP.md)
**Derived from:** [Original Implementation Plan](DownloadForge_Complete_Implementation_Plan.md) · [Gap Analysis Report](DownloadForge_Gap_Analysis_Report.md) · [AGENTS.md](../../AGENTS.md)
**Doc map:** [INDEX.md](INDEX.md) · **Agents implementing this plan:** start from [DownloadForge_Agent_Execution_Prompt.md](DownloadForge_Agent_Execution_Prompt.md)

> **Goal:** a general-purpose download manager equal to IDM that can download any lawful content from the internet. It runs on Linux and Windows first; Android follows if an ADR confirms it.
>
> **Order of work:** fix what already exists first (Phase 0). After that, every phase adds capability on top of a verified base. This plan follows the original plan's rule: *"Security and correctness before feature breadth."*

---

## How to use this plan

- Each task has an ID such as `P0-B1`, which you can paste into a commit message or an agent prompt.
- Each task lists its **Files**, its **Fix or Work**, its **Accept** criteria (must be shown by an automated test) and the **Skills** to load from [`.agents/skills/`](../../.agents/skills/).
- **Gap refs** such as `G§2.1` point to sections of the [Gap Analysis Report](DownloadForge_Gap_Analysis_Report.md). **Plan refs** such as `OP§12` point to the [Original Implementation Plan](DownloadForge_Complete_Implementation_Plan.md).
- A phase is **done only when its Exit Gate commands pass** and the results are pasted into the phase's status line. This rule follows AGENTS.md §3.3 and OP§22.
- After each task, run `graphify update .` (AGENTS.md §6) and commit atomically.

### Standard verification commands
```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
(cd extension && npm test)            # after P0-G1 merges the two extension trees
cmake -S desktop -B desktop/build && cmake --build desktop/build -j"$(nproc)"
ctest --test-dir desktop/build --output-on-failure   # after P0-T4
graphify update .
```

### Phase overview

| Phase | Name | Outcome | Depends on |
|---|---|---|---|
| **0** | **Stabilization: fix everything that exists** | Byte-exact downloads, no false "Complete", no hard-coded paths, honest docs | (none) |
| 1 | Persistence and crash recovery | Downloads survive restart, crash and power loss | 0 |
| 2 | Engine API contract and architecture records | `download-api` crate, versioned events and errors, ADRs, state machine | 0 (in parallel with 1) |
| 3 | Core IDM engine features | Speed limiter, per-server limits, Content-Disposition, duplicates, refresh link, settings | 1, 2 |
| 4 | Desktop UI parity | Options dialog, Download Complete dialog, full table, categories, themes | 3 |
| 5 | Queues, scheduler and automation | Working scheduler, sync queue, power actions, deterministic clock | 1, 2 |
| 6 | Browser integration parity | File-type monitoring, bypass key, confirmation, cookies, one extension source | 0, 4 |
| 7 | "Download anything" protocols | Native HLS and DASH, FTP, proxy, Digest/NTLM, yt-dlp fallback | 3 |
| 8 | Bulk and power-user tools | Batch wildcards, import/export, clipboard monitor, drop target, grabber, CLI | 4, 5 |
| 9 | Windows platform | Named pipe IPC, Win32 integration, NSIS that actually builds | 0, 4 |
| 10 | Android (decision gate) | ADR, then a JNI bridge and a Compose app | 2 |
| 11 | Hardening and performance | Fault injection, fuzzing, benchmarks, security review | 7, 8 |
| 12 | CI, packaging and release | GitHub Actions, signed artifacts, auto-update, store listings | 9 |
| 12F | Functionality completion (added 2026-11-13) | **Playlist download on every platform**, photo posts, quality choice everywhere, Windows run, remaining 🟡 gaps | 12 |
| 13 | Design system and UI redesign | One token set, new logo, Dark/Light/System themes, redesigned desktop, browser and Android UI | 12F (user decision 2026-11-13: functionality first, redesign after) |

```mermaid
flowchart LR
  P0[Phase 0 Stabilize] --> P1[1 Persistence]
  P0 --> P2[2 API contract]
  P1 --> P3[3 Engine features]
  P2 --> P3
  P1 --> P5[5 Scheduler]
  P2 --> P5
  P3 --> P4[4 Desktop UI]
  P4 --> P6[6 Browser]
  P3 --> P7[7 Protocols]
  P4 --> P8[8 Bulk tools]
  P5 --> P8
  P4 --> P9[9 Windows]
  P2 --> P10[10 Android]
  P7 --> P11[11 Hardening]
  P8 --> P11
  P9 --> P12[12 Release]
  P11 --> P12
  P12 --> P12F[12F Functionality completion]
  P12F --> P13[13 Design redesign]
```

---

# PHASE 0: Stabilization (fix every existing issue)

**Goal:** everything already built works correctly, is tested, and is described accurately. **No new features in this phase.**
**Status (2026-11-04):** 0-T, 0-B, 0-C, 0-D, 0-E and 0-H done; 0-F done except an unverified Windows build; 0-G done except the Instagram adapter module, moved to Phase 6. Details: [PROJECT_STATUS §0](../../PROJECT_STATUS_AND_ROADMAP.md).
**Skills:** `root-cause-debugging`, `automated-testing-qa`, `dynamic-chunk-segmentation`, `protocol-analysis`, `async-concurrency-tokio`, `code-review-excellence`, `security-hardening`.

Phase 0 is split into eight work packages. **Do 0-T first.** Each later fix must land together with the test that fails without it.

## 0-T: Test harness first (so every fix is proven)

| ID | Task | Files | Accept |
|---|---|---|---|
| **P0-T1** | Create a `download-testkit` dev crate: a configurable mock HTTP server based on the scratch harness used in the gap report. **Fault modes:** honour ranges; slow ranges (per-range delay); ignore Range (always 200); block HEAD (405); Content-Length on 206; drop the connection after N bytes; 429/503 with `Retry-After`; change the ETag mid-download; keep-alive with no close; gzip Content-Encoding; redirect chain; Content-Disposition. | new `crates/download-testkit/` (dev-dependency only) | The crate builds, and each mode has a self-test. |
| **P0-T2** | Integrity test matrix in `crates/download-core/tests/integrity.rs`. Every case computes the SHA-256 of the fixture and of the output. **Cases:** 1, 4, 8, 16 and 32 connections; files of 0 B, 1 B, 255 KiB, 8 MiB and 256 MiB (the large one is `#[ignore]`d for CI-slow). | new test file; `sha2` dev-dependency | **Expected to FAIL before the 0-B fixes.** This is the regression proof for G§2.1–2.3. |
| **P0-T3** | Lifecycle tests: pause, resume and compare SHA; stop; double start; cancel during probe; disk full (via a tmpfs size limit or an injected writer). | `crates/download-core/tests/lifecycle.rs` | All pass after 0-B and 0-C. |
| **P0-T4** | Hook the C++ ABI test into CTest. Add a Qt Test target for `DownloadsTableView`, IPC line parsing and category mapping. | `tests/test_c_abi.cpp`, `desktop/CMakeLists.txt`, new `desktop/tests/` | `ctest` passes. |
| **P0-T5** | Write the true test count into the docs (see P0-H1). Define the official command list in one place: this file's "Standard verification commands". | (none) | The numbers come from actual output. |

## 0-B: Engine byte integrity (critical)

| ID | Gap | Fix | Files | Accept |
|---|---|---|---|---|
| **P0-B1** | G§2.1 Split overrun | Before writing each chunk, the worker reads its segment's **current** `end` from the chunker. Compute `allowed = end + 1 - current_offset`, write only `chunk[..min(len, allowed)]`, then `break` once `allowed == 0`. `record_progress` must never let `downloaded` exceed the segment's length. | [engine.rs:210-255](../../crates/download-core/src/engine.rs#L210-L255), [dynamic_chunker.rs:88-95](../../crates/download-core/src/dynamic_chunker.rs#L88-L95) | The slow-range split case in P0-T2 matches the SHA. |
| **P0-B2** | G§2.1 Defence in depth | Before `assemble_parts`, check each part file's length equals its segment length, and that the final length equals `total_bytes`. Otherwise mark the job **Error("integrity")** and never Complete. Note: Phase 1 (P1-4) moves to one preallocated file with positional writes. | [download-files/src/lib.rs:145-180](../../crates/download-files/src/lib.rs#L145-L180), engine.rs:326-343 | A deliberately truncated or oversized part is rejected with an error. |
| **P0-B3** | G§2.2 Server ignores Range | In `fetch_range_with_auth`, when `start > 0` require a **206** and a `Content-Range` whose start and end match the request. A 200 when `start > 0` returns `HttpError::RangeIgnored`. The engine then falls back to **one connection from byte 0**: reset the chunker and delete the parts. Also send `Accept-Encoding: identity` and reject any other Content-Encoding (rule from the `dynamic-chunk-segmentation` skill). | [download-http/src/lib.rs:182-218](../../crates/download-http/src/lib.rs#L182-L218) | The ignore-range case matches the SHA. A gzip response is rejected. |
| **P0-B4** | G§2.3 Probe size | On a 206 response, take the size from the `Content-Range: */N` total, **before** `Content-Length`. Treat `Content-Length` as the size only on a 200. | [download-http/src/lib.rs:148-157](../../crates/download-http/src/lib.rs#L148-L157) | A HEAD-blocked fixture reports the true size. |
| **P0-B5** | If-Range drift | When `If-Range` makes the server return a 200 mid-download, restart the job from byte 0 and record a notice. Never append that 200 body to a part file. | engine.rs, download-http | The ETag-change case matches the SHA and has a notice. |

## 0-C: Engine robustness

| ID | Gap | Fix | Files | Accept |
|---|---|---|---|---|
| **P0-C1** | G§2.4 30 s total timeout | Use `connect_timeout(15 s)` and remove the total `timeout`. Add a **read-idle timeout** of 30 s (configurable) by wrapping `stream.next()` in `tokio::time::timeout`. Keep a 20 s total timeout only for the probe. | [download-http/src/lib.rs:70-77](../../crates/download-http/src/lib.rs#L70-L77), engine.rs:217 | The slow test (60 s at 100 KB/s) completes. A stalled connection fails within the idle window. |
| **P0-C2** | G§2.5 No retry | Add `RetryPolicy { max_attempts: 8, base: 250 ms, cap: 30 s, jitter }`. Retry on network errors, idle timeouts, 408, 429 and 5xx (except 501 and 505). Honour `Retry-After` up to 120 s. **Each retry resumes from the segment's `current_offset`.** Fail immediately on 401, 403, 404 and 410. | engine.rs worker loop; new `crates/download-core/src/retry.rs` | The drop-after-N and 429 cases match the SHA. A 404 gives Error with code `HTTP_404`. |
| **P0-C3** | G§2.5 Errors shown as "Paused" | Add `EngineError::{Network, Io, Integrity, RangeIgnored, HttpStatus(u16), RetriesExhausted}`. Return `Cancelled` **only** when the token was cancelled. The FFI maps errors to status 6 **with an error code and a message** (see P0-D3). | engine.rs:18-28 and :365-381; [download-ffi/src/lib.rs:1025-1068](../../crates/download-ffi/src/lib.rs#L1025-L1068) | The UI shows the real cause. |
| **P0-C4** | G§2.5 Write errors ignored | Replace `let _ = part_file.write_all(..)` with `?`-style propagation that produces `EngineError::Io`. Disk-full gives Error and the partial data is kept. | engine.rs:225, :261 | The disk-full case in P0-T3 passes. |
| **P0-C5** | G§2.7 Wrong speed | Speed is computed from one job-level `AtomicU64` byte counter over a 3 s sliding window that excludes resumed bytes. Throttle progress events to **one every 200 ms per job** (`performance-profiling` skill). | engine.rs:227-249 | Speed on resume is correct (unit test with an injected clock). |
| **P0-C6** | G§2.7 Split cap | `split_largest_active_segment` limits **active workers** to `max_connections`, not the total number of segments. Add a minimum-remaining threshold of 1 MiB (as in the skill) and test it. | [dynamic_chunker.rs:56-85](../../crates/download-core/src/dynamic_chunker.rs#L56-L85) | A test with 40 or more splits never exceeds N active workers. |
| **P0-C7** | Lock contention | Do not hold the chunker mutex while sending events. Clone the needed fields, then drop the guard. | engine.rs:227-249 | Throughput benchmark (P11) baseline is recorded. |

## 0-D: FFI and threading

| ID | Gap | Fix | Files | Accept |
|---|---|---|---|---|
| **P0-D1** | G§2.7 `block_on` on the UI thread | `df_download_add*` returns the job id **immediately** with status `Probing`. The probe runs inside `runtime.spawn`, and the result arrives as an event. `df_probe_url` becomes asynchronous (callback) or is documented as "worker-thread only". | [download-ffi/src/lib.rs:226](../../crates/download-ffi/src/lib.rs#L226), `:417`, `:530` | The Qt window stays responsive (a ≤16 ms event-loop stall check in a Qt test) while the mock server delays HEAD by 10 s. |
| **P0-D2** | G§2.7 Double start | `df_download_start` returns a new `DF_ERR_ALREADY_RUNNING` if the job is already in `active_jobs`. | download-ffi/src/lib.rs:673-682 | Unit test. |
| **P0-D3** | No error detail in the ABI | Add `error_code` (int32) and `error_message` (const char*, valid during the callback) to `df_progress_data_t`. Bump `DF_ABI_VERSION` and update `downloadforge.h` and `test_c_abi.cpp`. | [include/downloadforge.h](../../include/downloadforge.h), download-ffi | The C++ test reads the error text. |
| **P0-D4** | Inconsistent status codes | Use one `fn status_code(DownloadStatus) -> i32` everywhere. The SABR path currently maps Queued and Probing to 1 and Cancelled to 3; fix that. | download-ffi/src/lib.rs:712-719 vs 816-825 | A grep shows a single mapping, and there is a unit test. |
| **P0-D5** | Zeroed progress on SABR pause | The SABR and adaptive pause, stop and error events carry the real downloaded bytes and percent. | download-ffi/src/lib.rs:744-775 and :914-952 | The UI keeps its progress after pause. |
| **P0-D6** | Mux blocks a runtime thread | Wrap `mux_video_and_audio` in `tokio::task::spawn_blocking`. Report FFmpeg's stderr in the error. | download-ffi/src/lib.rs:871 | (none) |
| **P0-D7** | Duplicated callback code | The roughly 10 copies of the "build `DfProgressData` and call the callback" block become one `emit(ctx, &evt)` helper (`clean-code-refactoring` skill). | download-ffi | The file shrinks by about 400 lines and behaviour is unchanged (tests pass). |

## 0-E: Desktop (Qt) bugs

| ID | Gap | Fix | Files | Accept |
|---|---|---|---|---|
| **P0-E1** | G§2.8 Hard-coded paths | Remove **all** `/run/media/...` and `/tmp/...` literals. Downloads go to `QStandardPaths::DownloadLocation`. Parts and the DB go to `QStandardPaths::AppDataLocation` (Linux `~/.local/share/DownloadForge`, Windows `%LOCALAPPDATA%`). Store the choice in a minimal `Settings` class (QSettings) that the Phase 4 Options dialog extends. | [MainWindow.cpp:178-183](../../desktop/src/MainWindow.cpp#L178-L183), `:654-659`, `:805-810` | `grep -rn "/run/media\|/tmp/" desktop crates` finds nothing outside tests. |
| **P0-E2** | Delete Completed does nothing | Remove every row with status 5 from the table and the engine (`df_download_remove`, a new FFI call). | MainWindow.cpp:422-425 | Qt test. |
| **P0-E3** | Stop All misses jobs | Loop over **every** active row in the table and stop each. Add `df_download_stop_all` to the FFI. | MainWindow.cpp:396-406 | Qt test. |
| **P0-E4** | Delete is unsafe | Show a confirmation dialog with an "Also delete file from disk" checkbox. Cancel the job and delete its parts directory. | MainWindow.cpp:408-420 | No orphan `.part` files remain after delete (test). |
| **P0-E5** | IPC drops partial lines | Keep a `QByteArray` buffer for each socket, and parse only complete `\n`-terminated lines. Set a 1 MiB line limit. | [MainWindow.cpp:538-613](../../desktop/src/MainWindow.cpp#L538-L613) | Test with a 600 KB SABR payload delivered in 4 KB writes. |
| **P0-E6** | Category always "Video" | Add a shared `categoryForFilename(ext)` mapping (Compressed, Documents, Music, Programs, Video, Other), used by both the IPC path and the Add dialog. | MainWindow.cpp:555, :581; new `desktop/src/Categories.cpp` | Unit test. |
| **P0-E7** | Wrong error text | Show `error_message` from P0-D3 instead of the fixed "remote server rejected byte range". | MainWindow.cpp:256-258 | (none) |
| **P0-E8** | Relative asset paths | Put assets in a Qt resource file (`resources.qrc`, `:/branding/tray-idle.png`). | MainWindow.cpp:305-311, CMakeLists.txt | The app works when launched from any working directory. |
| **P0-E9** | No dialog for browser downloads | Double-clicking any row opens a `DownloadStatusDialog`, created on demand. | MainWindow.cpp:473-481 | (none) |
| **P0-E10** | HLS pause is a lie | Until native HLS arrives (P7-1), show HLS Pause as **Stopped (not resumable)** and replace the fake 50 % with FFmpeg `-progress pipe:1` parsing (out_time divided by duration). | MainWindow.cpp:783-939 | (none) |
| **P0-E11** | Single instance | Use `QLockFile` in AppData. A second launch forwards its arguments over IPC and exits. | main.cpp | (none) |

## 0-F: Security and IPC

| ID | Gap | Fix | Files | Accept |
|---|---|---|---|---|
| **P0-F1** | G§2.9 Unauthenticated `/tmp` socket | `QLocalServer` with `setSocketOptions(UserAccessOption)` and a per-user name: `$XDG_RUNTIME_DIR/downloadforge/ipc.sock` on Linux, a named pipe `\\.\pipe\downloadforge-<user>` on Windows. At startup the desktop writes a random 256-bit token to `AppData/ipc.token` (mode 0600). The bridge reads the token and sends it in every message, and the desktop compares it in constant time. | MainWindow.cpp:519-527, [download-bridge/src/main.rs:102-130](../../crates/download-bridge/src/main.rs#L102-L130) | A message without the token is rejected (test). |
| **P0-F2** | G§2.9 Bridge doesn't compile on Windows | `#[cfg(unix)]` UnixStream and `#[cfg(windows)]` `tokio::net::windows::named_pipe::ClientOptions`. Add a CI job: `cargo check --target x86_64-pc-windows-gnu -p download-bridge`. | download-bridge/src/main.rs | The cross-check passes. |
| **P0-F3** | G§2.9 Hard-coded GUI path | Look up the GUI via `DOWNLOADFORGE_DESKTOP`, then the bridge's own folder, then the install prefix. Remove the `/run/media` literals. | download-bridge/src/main.rs:72-100 | grep finds nothing. |
| **P0-F4** | G§2.9 No SSRF check | Add `download-http::policy::check_target(url)`: resolve the host and **block** loopback, link-local (169.254/16, fe80::/10), private ranges (10/8, 172.16/12, 192.168/16, fc00::/7) and the metadata IP. Apply it to the first URL **and to every redirect hop** (custom reqwest redirect policy). Add a user setting "Allow LAN downloads", off by default for browser-originated jobs and on for manual adds. | download-http/src/lib.rs, [protocol.rs:83-98](../../crates/download-bridge/src/protocol.rs#L83-L98) | Unit tests for each range. A redirect to 127.0.0.1 is blocked. |
| **P0-F5** | Browser-controlled destination | The bridge ignores any `directory` or path field from the extension. Only a filename is accepted, and it is sanitized. | download-bridge/src/protocol.rs | Test. |
| **P0-F6** | Secrets in logs | Add a `redact_url()` helper that strips query strings and tokens in every `eprintln!` and log line. Move to `tracing` with a file appender in AppData/logs. | all crates | grep shows no raw URL logging. |

## 0-G: Extension

| ID | Gap | Fix | Files | Accept |
|---|---|---|---|---|
| **P0-G1** | G§2.10 Duplicated trees | Merge into one `extension/src/` tree plus a small `build.mjs` (plain Node script, dev-only) that writes `dist/chrome` and `dist/firefox` with the right manifest. Delete the duplicates once both builds pass the tests. | `extension-chrome/`, `extension-firefox/` | 39 tests run once on the shared source, plus a manifest check for each browser. |
| **P0-G2** | Instagram fragility | Move the Meta CDN heuristics (`/m\d{2}/`, `efg`) and the React Fiber walker behind a `siteAdapters/instagram.js` module with **feature flags and graceful fallback** to generic sniffing. Add fixture tests from recorded (redacted) responses. | media-choices.js, instagram-page.js, content.js | When the adapter fails, the generic choice list still appears. |
| **P0-G3** | Native-host error UX | When the native host is missing, the popup shows "Desktop app not installed or not running" with a link to the setup instructions. | popup.html, background.js | (none) |

## 0-H: Documentation truth and governance

| ID | Task | Files |
|---|---|---|
| **P0-H1** | Rewrite the status section of `PROJECT_STATUS_AND_ROADMAP.md` with real ✅ / 🟡 / 🔴 values (Gap Report §3) and real test counts. Point its roadmap section to this plan. | [PROJECT_STATUS_AND_ROADMAP.md](../../PROJECT_STATUS_AND_ROADMAP.md) |
| **P0-H2** | Keep all 33 skill guides in the repository, including Graphify. Install its CLI separately. | [AGENTS.md](../../AGENTS.md), [setup guide](../agent-setup.md) |
| **P0-H3** | Bring the skills in line with the fixed design: `safe-filesystem-io` (positional writes, length checks), `sqlite-persistence` (DB location = AppData, not `$HOME/.downloadforge`), `dynamic-chunk-segmentation` (clamp rule P0-B1), `native-messaging-bridge` (token, per-user socket). | `.agents/skills/*/SKILL.md` |
| **P0-H4** | Keep private transcripts outside the repository. | Local records only |
| **P0-H5** | Add `CLAUDE.md` as a short entry point that points to AGENTS.md (OP§5.1). | `downloadforge/CLAUDE.md` or the root |
| **P0-H6** | Remove stale binaries from `packaging/linux/debian/usr/` and `appimage/AppDir/usr/` from git; the build scripts generate them. | `packaging/`, `.gitignore` |

### Phase 0 Exit Gate
- [ ] P0-T2 matrix: **100 % SHA match** at 1, 4, 8, 16 and 32 connections, under every fault mode.
- [ ] No status-5 event is ever emitted for a file whose length or SHA differs (an assertion runs inside the tests).
- [ ] `grep -rnE "/run/media|/tmp/downloadforge" downloadforge --include=*.rs --include=*.cpp --include=*.h` returns nothing.
- [ ] `cargo check --target x86_64-pc-windows-gnu -p download-bridge -p download-ffi` succeeds.
- [ ] All the standard verification commands pass. Real counts are recorded in PROJECT_STATUS.
- [ ] Gap Report §2 items are all marked fixed, each with its test name.

---

# PHASE 1: Persistence and Crash Recovery
**Original plan:** OP§11 · **Gap:** G§2.6 · **Skills:** `sqlite-persistence`, `crash-recovery-verification`, `safe-filesystem-io`

| ID | Task | Accept |
|---|---|---|
| P1-1 | **Schema v1 and migrations** (`refinery` or a hand-rolled `user_version` scheme). Tables: `downloads`, `segments`, `attempts` (an error history per job), `queues`, `queue_items`, `settings`, `site_credentials`. Keep `headers_enc` (encrypted with a key from the OS keyring) only for jobs that are still unfinished. Delete it once they complete. | The migration test goes from an empty DB to v1 and back. |
| P1-2 | A single **`JobStore` owner task**: the engine sends state changes over a channel, the store writes them in batched transactions (every state change, plus progress every 2 s). This gives one authoritative job state owner (OP§8). | `kill -9` during a download loses at most 2 s of progress and nothing is corrupted. |
| P1-3 | **Startup reconcile** (`crash-recovery-verification` skill): Downloading, Probing and Assembling become Paused. Compare segment progress with the bytes on disk. Revalidate with `If-Range` on resume. If the validator changed, restart and record a notice. | Test: crash while running, restart, resume, SHA match. |
| P1-4 | **Storage format v2:** one preallocated `name.ext.dfpart` file (`fallocate` / `set_len`), with workers doing **positional writes** (`seek` + write, or `pwrite` via `std::os::unix::fs::FileExt` / `windows::fs::FileExt`). Finalize with `fsync` and an atomic rename. This removes the assembly copy and makes split overruns impossible by design. | Throughput is at least the v1 baseline. The test matrix still passes. |
| P1-5 | The UI table loads its history from the engine at startup (`df_download_list`). | Restarting the app shows the full list. |
| P1-6 | Errors from SQLite are reported as `ENGINE_DB` events and never lost. | Test with a read-only DB. |

**Exit Gate:** a kill/restart test runs in a loop 50 times with random kill points, and every SHA matches.

**Status: ✅ Done, with fixes at review** (2026-11-05).
- Antigravity implemented the phase on `phase-1-persistence`. The Claude review fixed five integrity and correctness bugs before merging:
  - persisted progress could lead the bytes on disk;
  - unknown-length overflow gave an empty "Complete" file;
  - a stale tail after a non-range restart;
  - the category was overwritten;
  - `fallocate` errors were ignored.
- See [PHASE_1_REPORT.md §9](../../docs/reviews/PHASE_1_REPORT.md).
- 🟡 Carried to Phase 2 as P2-0a–c: adaptive/SABR persistence, an atomic cross-device finalize, and storage failures visible in the UI.

---

# PHASE 2: Engine API Contract and Architecture Records
**Original plan:** OP§3.1, OP§8, M4 · **Skills:** `senior-software-architect`, `state-machine-modeling` · **Status:** ✅ Complete on branch `phase-2-api` (see `docs/reviews/PHASE_2_REPORT.md`)

| ID | Task |
|---|---|
| P2-0 | **Phase 1 carry-overs**: (a) persist adaptive parent/child and SABR rows, and rebuild them on recovery; (b) an atomic cross-device finalize via `<dest>.dfpart` + rename; (c) storage-open and recovery failures visible in the UI. Details are in the execution prompt, Phase 2. |
| P2-1 | Create the `crates/download-api` crate with versioned `Command`, `Event` and `ErrorCode` types (serde). The FFI becomes a thin adapter over it, and the Android JNI layer will reuse it later. |
| P2-2 | Enforce the **state machine** in code: `Created → Queued → Probing → Downloading ⇄ RetryWait → Assembling → Verifying → Complete`, plus `Paused`, `Stopped`, `Error` and `Removed`. Each transition goes through one `transition()` function that rejects illegal moves. This adds the plan's `retry-wait` and `verifying` states (OP§7.4). |
| P2-3 | Write these documents: `docs/architecture/{system-architecture,component-boundaries,ffi-boundaries}.md`, `docs/security/threat-model.md`, and `docs/decisions/ADR-000x-*.md`. |
| P2-4 | **ADRs that must be written:** (1) appended part files vs. a preallocated file; (2) per-user IPC with a token; (3) site adapters and the access-control boundary (YouTube SABR PoToken reuse and Instagram React Fiber reading, against OP§1.1); (4) yt-dlp as an optional external backend; (5) whether Android stays in scope; (6) the HLS engine (native vs. FFmpeg). |
| P2-5 | Error code catalogue: `NET_*`, `HTTP_<code>`, `IO_*`, `INTEGRITY_*`, `POLICY_SSRF`, `AUTH_REQUIRED`, `LINK_EXPIRED`, and so on, each with a user-facing message. |

**Exit Gate:** the ADRs are reviewed by the user, the FFI depends on `download-api`, and the state-machine property tests pass.

---

**Phase 2 status: ✅ Done, with fixes at review** (2026-11-05, merged as `d5fc935`).
- The Claude review fixed four defects before merging:
  - an SSRF regression on recovered jobs;
  - the state machine was not wired into the engine (restarting a Complete job made a second copy);
  - the error catalogue missed most of the codes the engine emits;
  - no ABI bump, plus a stale `.so` in CMake.
- ADR-0003 (user-click session forwarding plus optional yt-dlp) and ADR-0005 (Android later, at Phase 10) were decided by the user.
- See [PHASE_2_REPORT.md §9](../../docs/reviews/PHASE_2_REPORT.md).

---

# PHASE 3: Core IDM Engine Features
**Status: ✅ Done, with fixes at review** (2026-11-05). Merged into `main` as `a549bcf`. The review found P3-6 (settings at start-up) and P3-9 (hooks) not wired in, and made fixes in P3-1, P3-2, P3-3, P3-5 and P3-7 (11 findings, [PHASE_3_REPORT.md §9](../../docs/reviews/PHASE_3_REPORT.md)). Result: 148 passed / 2 ignored; crash gate 50/50; ctest 2/2; clippy `--all-targets` clean; DF_ABI_VERSION = 5. P3-4's UI focus path and `Ask` dialog move to Phase 4.
**Skills:** `token-bucket-rate-limiter`, `protocol-analysis`, `rust-core-engine`

| ID | Feature | Detail | Accept |
|---|---|---|---|
| P3-1 | **Speed limiter** | A global token bucket plus a bucket per job, shared by all workers. Can be changed at runtime. 0 means unlimited. | The measured rate is within ±5 % of the limit (mock server). |
| P3-2 | **Max connections per server** | A semaphore per host (IDM's "max connections per server" setting) applied across all jobs. | Test. |
| P3-3 | **Filename resolution** | `Content-Disposition` (`filename*` RFC 5987 before `filename`), then the final URL after redirects, then a MIME-type extension guess. Limit names to 180 characters. | Fixtures. |
| P3-4 | **Duplicate handling** | Same URL already active: focus the existing job. File exists: setting is Rename, Overwrite or Ask. | Test. |
| P3-5 | **Refresh download address** | Replace the URL of a Paused or Error job while keeping its bytes, if the size and validator match. Works from the UI, and from the browser via "pick new link". | Test with the expired-token fixture. |
| P3-6 | **Settings service** | Defaults, plus a `settings` table, plus change events. Settings: max concurrent jobs, connections, speed limits, timeouts, retry counts, folders, category folders, file policy, proxy and so on. | (none) |
| P3-7 | **Optional checksum verification** | The user may paste a SHA-256, SHA-1, MD5 or CRC32 value. It is computed during the positional write, or as a final pass. The `Verifying` state is shown. | Test. |
| P3-8 | **HTTP/2** | Enable reqwest's `http2` feature. Many CDNs then multiplex several segments on one TCP connection; document this behaviour. | Benchmark. |
| P3-9 | **Post-download actions** | Open the file, open the folder, an antivirus hook (run a user-configured command with the file path, the way IDM does), and an option to keep or delete the original after a conversion. | (none) |

---

# PHASE 4: Desktop UI Parity
**Status: ✅ Done, with fixes at review; P4-1, P4-2, P4-9, P4-10 🟡** (2026-11-06). Merged into `main` as `4f1ee7b` (review fixes `827f5d9`). The review found 20 defects ([PHASE_4_REPORT.md §9](../../docs/reviews/PHASE_4_REPORT.md)). Among them: the Complete dialog and notifications never fired; ~15 options were stored but unused; Ask→Overwrite was ignored; a probe use-after-free; Redownload forced `public_only`; staged screenshots. Result: Rust 156 passed / 2 ignored; crash gate 50/50; extension 42; ctest 2/2 (34 QtTest results on real widgets; 10 real downloads with ≤ 16 ms event-loop gaps); clippy `--all-targets` clean; DF_ABI_VERSION = 6. 🟡 items are owned by later phases: theme/language/temp folder (11), file types (6), queue picker (5), translations (11), sounds need `qt6-multimedia-dev`.
**Skills:** `idm-ui-recreation`, `connection-segment-visualizer`, `desktop-system-integration`, `native-design-system`, following [GRAPHICS_PIPELINE.md](../../GRAPHICS_PIPELINE.md) for any new asset.

| ID | Component | Contents |
|---|---|---|
| P4-1 | **Options dialog** (tabbed) | **General:** browser integration on/off, start on login, single-click behaviour, show the Download File Info dialog. **File types:** monitored extensions, minimum size, excluded sites. **Save To:** a folder for each category plus the temp folder. **Downloads:** start immediately or ask, Download Complete dialog on/off, duplicate policy. **Connection:** connections per download, per server, speed limits, timeouts, retries. **Proxy** (P7-4). **Site Logins** (the existing SiteManager). **Sounds** for each event. **Appearance:** Cyber-Industrial dark or a classic light theme, toolbar size, language. |
| P4-2 | **Download File Info** dialog (before start) | URL, category, save-as name with probe results (size, resumable yes/no), folder, "remember folder for category", description, Start Now, Download Later (pick a queue), Cancel. |
| P4-3 | **Download progress dialog** for every job | Status, speed, ETA, resume capability. Tabs: connections (the visualizer), speed limiter for this job, "on completion" (open, shutdown and so on). Show/hide details. |
| P4-4 | **Download Complete dialog** | Open, Open with, Open folder, Close, "don't show again". |
| P4-5 | **Main table** | Sorting, multi-select (Ctrl/Shift), keyboard navigation, context menu (Open, Open folder, Copy URL, Redownload, Refresh address, Move to queue, Properties, Delete), search and filter (Ctrl+F), column visibility and order saved in QSettings. |
| P4-6 | **Category tree** | Automatic categorizing, user-defined categories with their own extensions and folders, plus Unfinished / Finished / Queues and queues that can be expanded. |
| P4-7 | **Status bar** | Total speed, active count, quick speed-limiter toggle (the existing `tb-speed-limiter.png`). |
| P4-8 | **Tray** | Menu: Show, Pause all, Speed limiter submenu, Exit. Notifications use the platform API (libnotify / Windows toast). |
| P4-9 | **Accessibility and i18n** | Accessible names on all widgets, keyboard shortcuts, `tr()` everywhere, a `.ts` translation scaffold (OP§14). |
| P4-10 | **Sounds** | Per event: complete, failed, queue finished. User-chosen `.wav` files, played with Qt Multimedia. Remove the `paplay` dependency. |

**Exit Gate:** Qt Test plus a manual checklist run on a clean user account. The UI stays responsive (a ≤16 ms stall check) while 10 downloads run.

---

# PHASE 5: Queues, Scheduler and Automation
**Status: ✅ Done, with fixes at review; P5-4 🟡** (2026-11-06). Merged into `main` as `3662724` (review fixes `925a6b1`). The review found 15 defects ([PHASE_5_REPORT.md §9](../../docs/reviews/PHASE_5_REPORT.md)). Among them: "queue finished" without a power action never fired; stop times paused nothing; schedules ran in UTC; finished jobs re-ran after restart; built-in queue items could not persist; upserts wiped user columns; a deleted job blocked its queue; the periodic sync never ran and bypassed `public_only`; Exit did nothing. Result: Rust 174 passed / 2 ignored; crash gate 50/50; extension 42; ctest 2/2 (37 QtTest results); clippy `--all-targets` and fmt clean; DF_ABI_VERSION = 7. `zbus` approved by the user. P5-4 🟡: Windows power actions are Phase 9.
**Original plan:** OP§13 · **Gap:** G§2.7 · **Skills:** `queue-scheduler-automation`, `state-machine-modeling`

| ID | Task | Accept |
|---|---|---|
| P5-1 | An injectable `Clock` trait, with `SystemClock` and `TestClock`. | Deterministic tests that use no sleeps. |
| P5-2 | A scheduler **tick task** in the engine (every 1 s): start and stop times, days of the week, "once" or "daily", the number of files to download at the same time, and the number of retries for failed files. | TestClock simulates a week of schedule. |
| P5-3 | **Queue advance:** call `on_job_completed()` from the engine whenever a job's state ends. The next job starts and queue priorities are respected. | Test. |
| P5-4 | **Power actions** after the queue finishes: exit the app, sleep, hibernate, shut down, disconnect. Show a cancellable 30 s countdown dialog first. Use `logind` over D-Bus on Linux instead of running `systemctl`. | Tested with a mocked executor. |
| P5-5 | **Synchronization queue:** a periodic HEAD/validator check of finished files, and a new download if the remote file changed (IDM feature). | Test with the ETag-change fixture. |
| P5-6 | Make the Scheduler dialog a faithful view of engine state, and keep the queues in SQLite (P1-1). | (none) |

---

# PHASE 6: Browser Integration Parity
**Status: ✅ Done, with fixes at review; P6-5, P6-FFI 🟡** (2026-11-06). Merged into `main` as `45c5f18` (review fixes `8e3bae8`). The review found 11 defects ([PHASE_6_REPORT.md §9](../../docs/reviews/PHASE_6_REPORT.md)). Among them: link-picker downloads lost `public_only`; a double free on quit with a bridge connected; the adaptive parent never stored `public_only`; the Alt bypass leaked for 3 s; the optional cookies permission was never requested; a versionless bridge counted as compatible; tests read the real user DB and called a test-only helper; two cited tests did not exist. Result: Rust 180 passed / 2 ignored; crash gate 50/50; extension 58; ctest 2/2 (40 QtTest results); clippy and fmt clean; DF_ABI_VERSION = 8. 🟡: subtitle option (P7-7); adaptive refresh has no caller and cannot refresh a failed job (P7-9).
**Original plan:** OP§17 · **Skills:** `webextension-manifest-v3`, `native-messaging-bridge`, `cookie-context-forwarding`, `dom-media-sniffing`, `streaming-media-capture`

| ID | Task |
|---|---|
| P6-1 | Interception rules synced from the desktop settings: monitored file extensions, minimum size, excluded sites, and a **bypass modifier** (Alt-click downloads with the browser, the way IDM does). |
| P6-2 | Optional **confirmation**: the desktop shows Download File Info before it accepts the job (OP§3.2 "ask for user consent"). |
| P6-3 | Optional `cookies` permission: `cookies.getAll({url})` for direct links that carry no recorded request context. Cookies are kept in memory only, per the `cookie-context-forwarding` skill. |
| P6-4 | **"Download all links"** picker: the page and selection link lists are sent to a desktop dialog with filters (extension, regex) and checkboxes. |
| P6-5 | **Floating panel parity**: a quality list (360p up to 4K), audio-only MP3/M4A, a subtitle option (P7-7), hide on this site, and a works-in-fullscreen check. |
| P6-6 | Message schema validation (JSON Schema) on both sides, with a protocol version field. A clear UI state when the extension and desktop versions don't match. |
| P6-7 | Packaging: a Chrome Web Store zip, a signed AMO XPI, an Edge listing. The native host manifest's allowed IDs come from one config file. |

---

# PHASE 7: "Download Anything" Protocols
**Skills:** `hls-ts-stream-assembly`, `ffmpeg-pipeline`, `audio-conversion`, `protocol-analysis`

**Status: ✅ Done, with fixes at review; P7-9 🟡, Instagram inline DASH 🔴 → P8-0** (2026-11-08). Antigravity did P7-1 and P7-2; Claude Code fixed 9 defects in them and did P7-3 … P7-10; an independent review fixed 19 more ([PHASE_7_REPORT.md §9](../../docs/reviews/PHASE_7_REPORT.md)): HLS AES-128 IV, HLS/DASH bypassing the proxy, DASH track doubled on resume, DASH overwriting files, DASH BaseURL / `r=-1` / SegmentBase, Site Manager wildcard leaking passwords, yt-dlp fetching local pages, FTPS handshake hangs. Result: Rust 283 passed / 4 ignored; crash gate 50/50; extension 65; ctest 2/2 (45 QtTest); clippy and fmt clean; DF_ABI_VERSION = 9. Open, first in Phase 8: Instagram inline DASH (bridge protocol v2), SABR browser refresh.

| ID | Capability | Detail |
|---|---|---|
| P7-1 | **Native HLS engine** (`crates/download-hls`) | Parse master and media playlists, pick a variant and the audio group, fetch segments in parallel with retry, **AES-128** decryption (key URI plus IV), `EXT-X-MAP` init segments, byte-range HLS, **resume per segment** (persisted), live detection (record until stopped). FFmpeg is used **only** for the final remux. Replaces the C++ FFmpeg subprocess path (OP§3.2 rule). |
| P7-2 | **Native MPEG-DASH** (`crates/download-dash`) | MPD parsing (SegmentTemplate, SegmentList, SegmentBase with sidx), choice of representation, parallel segment fetch, mux. Generalizes the Instagram-specific DASH handling. |
| P7-3 | **FTP / FTPS** | `suppaftp` (async): REST resume, several connections via REST offsets, passive mode, Site Manager credentials. SFTP is optional (`russh-sftp`). |
| P7-4 | **Proxy** | HTTP, HTTPS and SOCKS5 (with auth), the system proxy (env vars, GNOME/KDE settings, WinINet), PAC files optional, rules per site. |
| P7-5 | **Auth** | Digest and NTLM (via the `reqwest` ecosystem or a custom handler). Site Manager passwords move to the **OS keyring** (`keyring` crate: libsecret or Windows Credential Manager), removing the plain-text column. |
| P7-6 | **yt-dlp fallback backend** (optional, per ADR-4) | When no native adapter matches the URL, the user can choose "Use extended site support". It runs a system or bundled `yt-dlp` as a subprocess, parses its JSON progress, and passes direct media URLs back to the DownloadForge engine when possible, so they get multi-connection acceleration. |
| P7-7 | **Subtitles and conversion** | Download WebVTT/SRT tracks, convert to MP3 or M4A (bitrate choice, ID3 tags), and remux to MKV or MP4 as a post-step, all through the existing muxer and `audio-conversion`. |
| P7-8 | **Site adapters registry** | YouTube SABR, Instagram, TikTok and X become pluggable adapters with health checks. Generic sniffing (HTTP media, HLS, DASH) is always the fallback. |
| P7-9 | **SABR resume and retry** | Persist the SABR session state for each format. Retry on 5xx and redirect. When a session has expired, ask the browser for a fresh one. |
| P7-10 | Torrent and magnet links (optional, low priority) | A `librqbit` backend behind a feature flag. |

**Exit Gate:** each protocol has a mock-server or fixture SHA test. HLS with AES-128 decrypts correctly. FTP resume matches the SHA.

---

# PHASE 8: Bulk and Power-User Tools

**Status: ✅ Done, with fixes at review; P8-0c and P8-3 🟡 (rest → P9-0), P8-7 ⏭** (2026-11-09). Antigravity implemented it; an independent review fixed 20 findings ([PHASE_8_REPORT.md §9](../../docs/reviews/PHASE_8_REPORT.md)):
- Instagram inline DASH broken for every real post (no base URL);
- SABR refresh with no caller, and dead after a restart;
- the Site Grabber ignoring `public_only` and blocking the UI;
- dropped and imported links not public-only and never started, and imported lists choosing the folder;
- `--add` dropped at cold start;
- the clipboard firing on any URL with a query;
- non-existent batch queue names;
- the FTP URL password in SQLite;
- the job's login and cookies sent to a redirected host;
- `If-Range` lost on re-authentication;
- the proxy password in yt-dlp's argv.

Result: Rust 327 passed / 0 failed / 4 ignored; torrent 1; crash 50/50; extension 65; ctest 2/2 (52 QtTest); fmt and clippy (also `--features torrent`) clean; DF_ABI_VERSION = 10; bridge protocol 2. Open, first in Phase 9 (P9-0): FTP 421 concurrency, proxy host validation, keyring calls off the UI thread, segment-retry backoff, the Basic-over-http opt-in UI, browser interception of extension-less links.

| ID | Feature | Status |
|---|---|---|
| P8-0 | **Phase 7 carry-overs, first:** Instagram inline DASH through bridge protocol v2 and `df_download_add_dash_manifest` (delete the regex MPD parsing); SABR refresh from the browser; the review leftovers in PHASE_7_REPORT §9.3 (FTP 421, FTPS session reuse, no Basic over http, 401 after redirect, proxy host validation, yt-dlp `--proxy`, keyring off the UI thread, HLS/DASH segment retry, FTP URL passwords). | ✅ |
| P8-1 | **Batch download** with wildcards: `https://site/img[001-250].jpg`, letters `[a-z]`, a step size. Shows a preview list before adding. | ✅ |
| P8-2 | **Import and export** of URL lists (`.txt`, `.lst`, `.csv`) and of the full job list (`.json`), assigned to a queue. | ✅ |
| P8-3 | **Clipboard monitor**: when a URL whose extension is monitored appears, show a toast to add it. On or off in Options. | ✅ |
| P8-4 | **Drop-target window**: a small always-on-top window that accepts links dragged from any app. | ✅ |
| P8-5 | **Site Grabber (spider)**: start URL, depth, same-domain or not, file-type filters, include/exclude patterns, limits on pages and files, and politeness (robots.txt, delay). Results are shown in a picker. | ✅ |
| P8-6 | **CLI**: `downloadforge --add URL [--dir D] [--name N] [--queue Q] [--start] [--silent]`, forwarded to the running instance over IPC (the same idea as IDM's `/d /p /f /n /a /s`). | ✅ |
| P8-7 | **Global hotkeys** (optional) and "download link under cursor". | Omitted (optional) |

---

# PHASE 9: Windows Platform
**Original plan:** OP§14 · **Skills:** `windows-packaging`, `desktop-system-integration`

**Status: P9-0 ✅ (Linux); P9-1…P9-5 🟡** (2026-11-11). Merged into `main` after an independent review that fixed 14 defects ([PHASE_9_REPORT.md §9](../../docs/reviews/PHASE_9_REPORT.md)). The worst:
- the desktop test suite overwrote the user's real browser manifests;
- deleted jobs came back after a restart;
- SABR redirects bypassed public-only;
- an unusable manual proxy made yt-dlp connect directly;
- the FTP 421 shrink could hang a job;
- the Win32 `TOKEN_PRIVILEGES` layout was wrong;
- the installer shipped the bridge as the app.

The Rust side cross-compiles and passes clippy for `x86_64-pc-windows-gnu`. Nothing has run on Windows, and there is no MSVC + Qt desktop build yet. Result: Rust 340 passed / 0 failed / 4 ignored; torrent 1; crash 50/50; extension 66; ctest 2/2 (54 QtTest); fmt and clippy clean; DF_ABI_VERSION = 11. Open, first in Phase 10 (P10-0): PHASE_9_REPORT §9.3. The Windows run needs the user's machine or a CI runner.

| ID | Task |
|---|---|
| P9-1 | A Windows build of the desktop app (MSVC plus Qt 6), with `download_ffi.dll` and the bridge `.exe`. |
| P9-2 | Named-pipe IPC (completed from P0-F1/F2), toast notifications, a Run key for autostart, file-type icons through `SHGetFileInfo`. |
| P9-3 | Native messaging registry keys for Chrome, Edge, Brave and Firefox (HKCU), written by the installer and repaired by the app. |
| P9-4 | Power actions through `SetSuspendState` and `InitiateSystemShutdownEx`, not shell commands. |
| P9-5 | The NSIS installer is produced by CI and tested on a clean Windows VM: install, browser setup, download, upgrade, uninstall. |

---

# PHASE 10: Phase 9 carry-overs, then Android
**Original plan:** OP§9, OP§16 · **Decision:** ADR-0005 keeps Android, for this phase.
- **Merged to `main` on 2026-11-12 after an independent review, run on the user's phone (Android 15):** 15 findings fixed ([PHASE_10_REPORT.md §9](../../docs/reviews/PHASE_10_REPORT.md)). The worst: resuming crashed the app, no job survived process death (`recover()` got the parts folder), one listener slot, shares dropped, hidden notification; the report's P10-0 test names did not exist.
  - Status: P10-0 ✅ except the FTP 421 floor and the SABR re-send line (tests pass without them) 🟡; P10-1 ✅; P10-2 🟡 (no folder/connections settings); P10-3 🟡 (WorkManager not done); P10-4 ✅; P10-5 ✅; P10-6 ✅.
  - Result: Rust 354 passed / 0 failed / 4 ignored; torrent 1; crash 50/50; extension 66; ctest 2/2 (`desktop_units` 56); Android unit tests 2; fmt and clippy clean. DF_ABI_VERSION = 11.
  - Open, first in Phase 11 (P11-0): PHASE_10_REPORT §9.3. **User decision 2026-11-12: bundle yt-dlp in the Android app** for YouTube/Instagram/Facebook/TikTok.

---

# PHASE 11: Hardening and Performance
- **Merged to `main` on 2026-11-12 after an independent review on the user's phone and in their Chrome:** 12 findings fixed ([PHASE_11_REPORT.md §9](../../docs/reviews/PHASE_11_REPORT.md)). The report had marked yt-dlp ✅ with three of four sites failing in its own log. Now: Android downloads YouTube, Facebook and TikTok (yt-dlp downloads itself when a site refuses the engine, ADR-0007), Instagram after an in-app sign-in; the extension lists TikTok's real video per quality; the desktop status window completes; the bridge launcher no longer runs a stale binary; the `ftp_ffi` flake is fixed.
  - Result: Rust 367 / 0 / 4; torrent 1; crash 50/50; extension 72; ctest 2/2 (`desktop_units` 57); Android unit tests 7; fmt and clippy clean. DF_ABI_VERSION = 11.
  - Open (PHASE_11_REPORT §9.3): Android ffmpeg for HD merges (new dependency, ask), yt-dlp downloads in the app's job list, re-check Facebook/Instagram extension menus.
**Original plan:** OP§19 · **Skills:** `security-hardening`, `performance-profiling`, `code-review-excellence`

- Failure injection over the whole testkit matrix; cancel-race and pause/resume stress tests (10,000 iterations).
- `cargo fuzz` targets for the UMP parser, the HLS/DASH parsers, the native messaging framing and Content-Disposition parsing.
- A security review of the FFI (no remaining `unwrap()` in FFI paths, `catch_unwind` on every export), the bridge, IPC and path handling.
- Benchmarks:
  - throughput at 1 and 10 Gbps on localhost, and on a real 100 Mbps link
  - CPU per GB
  - memory with 50 jobs
  - UI frame stall
  - DB write latency

  Record the numbers in `docs/testing/benchmarks.md`; no claims without numbers (OP§19).
- `cargo audit`, `cargo deny` (licences: FFmpeg is GPL, so ship it as a separate binary), `clang-tidy`.

---

# PHASE 12: CI, Packaging and Release
**Original plan:** OP§20 · **Skills:** `linux-packaging`, `windows-packaging`

**Status: ✅ Done, with fixes at review; P12-1, P12-2 AppImage, P12-3, P12-6 CI signing 🟡; store listings ❌ → 12F** (2026-11-14). Merged into `main` as `871c529` (review fixes `ac93de2`). The review found 12 defects ([PHASE_12_REPORT.md §9](../../docs/reviews/PHASE_12_REPORT.md)): the release APK crashed at launch (R8), desktop Add URL gave MP3 for every quality and pre-selected one, the chosen format was lost on restart, the update feed pointed at a placeholder repository, the Android fallback re-picked by height, the AppImage script wrote a tarball, the `.deb` had no Qt dependency, the engine finished an empty file when HEAD said `Content-Length: 0`, and the Facebook menu read nothing from facebook.com. Result: Rust 379/0/4; torrent 1; crash 50/50; extension 80; ctest 3/3 (`desktop_units` 60); Android 29; fmt/clippy clean; DF_ABI_VERSION = 12. Open items: P12F-6.

- **GitHub Actions jobs:** fmt, clippy, test (Linux and Windows), Windows cross-check, Qt build, extension tests, packaging smoke tests, `cargo audit`.
- **Linux:** a `.deb` built in CI (no committed binaries), a real **AppImage** (`appimagetool`), optional Flatpak; install, upgrade and uninstall smoke tests in a container.
- **Windows:** an NSIS installer, a portable zip and a code-signing plan.
- **Releases:** SHA256SUMS, release notes, build provenance and third-party notices (FFmpeg and yt-dlp source offers, as described in awesome-downloader's RELEASING.md).
- **Auto-update:** check a signed release feed and ask before downloading or restarting; never restart while downloads are active.
- **Stores:** Chrome Web Store, AMO and Edge Add-ons listings with a privacy policy (model: awesome-downloader `PRIVACY.md`).
- **Android (added 2026-11-12, user decision):** a signed release APK built in CI. The keystore stays out of git and lives in a CI secret. R8 keep rules for UniFFI/JNA. Licence notices for the bundled yt-dlp/Python. Distribution through GitHub releases, with F-Droid optional (Google Play rejects YouTube downloaders). Install-and-update smoke test on the user's phone.


---

# PHASE 12F: Functionality Completion
**Status: ✅ Merged with fixes at review; P12F-2 ❌, several 🟡** (2026-11-15). Merged into `main` as `bf89da7` (review fixes `b430335`). The review on the phone, in Chrome and on the desktop fixed 19 findings ([PHASE_12F_REPORT.md §9](../../docs/reviews/PHASE_12F_REPORT.md)): the extension's playlist button had no bridge action and never showed; batches did not survive a crash (desktop queue state never saved, Android loop in memory); the TikTok WebView fallback never ran on the phone; the redownload flake was a real `public_only` bug (active duplicates). Added at the user's request: IDM-style type folders (desktop, Android), GNOME's "Open with" chooser (Qt6::DBus, approved), Open/Open folder in the Download complete window. Result: Rust 408/0/4; torrent 1; crash 50/50; extension 87; ctest 3/3 (`desktop_units` 68); Android 48; fmt/clippy clean; 22 mutants killed; DF_ABI_VERSION = 13. Open (§9.2): P12F-2 photo posts (O-1), Facebook rows only on the watch page (O-2), adaptive refresh caller (O-3), extension User-Agent handoff (O-4), Windows and the user's decisions (O-9).
**Added 2026-11-13 (user decision).** The project must be functionally complete before the redesign: Phase 13 starts only after this phase is merged. **Antigravity implements** on branch `phase-12f-functionality` (from `main` after the Phase 12 merge); **Claude Code reviews** (HANDOFF §3–§4, on the user's phone and in the user's Chrome).
**Inputs:** the gap table in `DOCS/CONTINUE_CHAT.md` ("What is still incomplete", F-1…F-10) and the Phase 12 review findings (`PHASE_12_REPORT.md` §9.3).
**Rules:** no new crate, Gradle dependency or tool without asking the user (one question each); every cited test exists and fails with its fix reverted; anything not run on the phone, in Chrome or on Windows is 🟡.

### P12F-1 Playlist download (desktop, Android, browser extension)

**Goal:** a playlist, channel tab or multi-video page link (YouTube playlist/`list=`, channel "Videos", Facebook/Instagram/TikTok profile lists where yt-dlp supports them) downloads all or some of its videos, in one quality chosen once, as ordinary jobs.

**Flow (same on every platform):**
1. **Detect.** yt-dlp `--flat-playlist --dump-single-json` (fast: titles, ids, durations; no per-video formats). A link with both `v=` and `list=` asks: "This video" or "The whole playlist (N videos)".
2. **Select.** A playlist dialog/screen: title, count, total duration; a checkbox list (title, duration, index) with Select all / none and a range field (`1-10, 15`); the destination folder (default: a sub-folder named after the playlist); "Number the files" (`001 - Title`), on by default.
3. **Quality once.** One choice for the batch: Best up to 2160p / 1440p / 1080p / 720p / 480p / 360p, or Audio only (M4A / MP3). For each entry it means "the best format at or below that height" (never higher; H.264 + AAC first), so entries with fewer qualities still download. The app never picks without the user (HANDOFF §2, 2026-11-13).
4. **Queue.** One job per selected entry, added to a queue named after the playlist (desktop and Android queues, Phase 5), started in playlist order with the queue's concurrency limit. Each entry is resolved **when its job starts**, not up front (stream URLs expire).
5. **Report.** Per-entry status in the job list; private, deleted, region-blocked or login-only entries are marked "Skipped: <reason>" and do not stop the rest. A summary at the end: "48 downloaded, 2 skipped".

**Per platform:**
- **Engine / FFI (`download-ytdlp`, `download-ffi`):** `parse` stops refusing `_type: playlist` (today: "this is a playlist; open a single video"); a new resolver call returns the flat entry list (bounded: refuse more than 5,000 entries unless the user raises the limit; never allocate before the bound). A new FFI function adds a playlist batch (entry ids + quality rule + queue) asynchronously (A5.4: no blocking FFI call). Entry jobs store their source page URL and the quality rule, so a restart resumes them and re-resolves expired URLs (P7-9 path). `public_only` is kept on every entry (A5.15). `DF_ABI_VERSION` bumped.
- **Desktop (Qt):** Add URL detects a playlist and opens the playlist dialog; the drop target, clipboard monitor and import paths do the same (A5.16: a production caller for every new FFI function).
- **Android:** a shared or added playlist link opens a Playlist screen (selection + quality rule) instead of the single-video quality popup; entries run through `DownloadRouter.download` (engine, or yt-dlp + ffmpeg for merged qualities), one notification summary for the batch; survives process death (WorkManager / the engine DB, not memory).
- **Extension:** on a playlist page (YouTube `list=`, channel videos tab) the floating button offers "Download playlist (N)"; the selection happens in the desktop app's dialog (handed over through the bridge with the page URL and headers), not in the page.

**Accept (tests):**
- `download-ytdlp`: parsing a playlist fixture (flat entries, nested playlists flattened, unavailable entries kept with a reason, the 5,000 bound) — fixtures recorded from real yt-dlp output, no network.
- FFI: a batch of 3 entries against `download-testkit` (yt-dlp stub) completes with the right SHA-256 for each file; `kill -9` after entry 1 → restart → entries 2 and 3 finish and entry 1 is not downloaded again; a failing entry is skipped and the others finish.
- Quality rule: "720p" on entries offering {1080, 720, 480}, {480, 360} and {1080 only} gives 720, 480 and "Skipped: no format ≤ 720p" (or the documented fallback) — unit-tested on all three platforms' rule code.
- Android JVM tests for the selection/range parser and the per-entry rule; desktop `desktop_units` for the dialog (range field, select all, numbering).
- **Device and browser (required, by the reviewer):** a real YouTube playlist of 3–5 short videos downloaded on the phone and on the desktop, numbered, in the chosen quality (`ffprobe` height and duration per file); "This video" vs "Whole playlist" on a `v=&list=` link; the extension's "Download playlist" in the user's Chrome.

### P12F-2 Photo posts on desktop and in the extension
Instagram photo, "photo + music" and carousel posts (yt-dlp: "There is no video in this post") download at full size on the desktop and from the extension, as Android does since 2026-11-13 (`android/.../extractor/InstagramMedia.kt`: `www.instagram.com/api/v1/media/<id>/info/`, the CDN's `stp=dst-jpg` decides the file extension). Carousels: every item, numbered. Accept: fixture tests for the media-info JSON (photo, video, carousel, mixed); the user's three posts from 2026-11-13 downloaded on the desktop.

### P12F-3 Quality choice everywhere
No path downloads a quality the user did not choose (desktop Add URL, extension menus, Android share/Add, playlists). A failed lookup shows the error; it does not fall back to "best". Accept: a grep/test per entry path, and the Phase 12 review's findings on P12-0.3/P12-0.4.

### P12F-4 Windows run
Build the Qt desktop with MSVC on the user's Windows machine/VM or the CI Windows runner; run P9-1…P9-5 (pipe IPC, toasts, Run key, native-messaging registry keys, power actions, NSIS on a clean VM). Until run, 🟡.

### P12F-5 Remaining gaps
F-6 adaptive/SABR refresh callers, F-7 duplicate "Ask" path (incl. the Android re-share that makes a `(1)` copy without asking), F-8 sounds, F-9 Android parity re-check on the phone. Details: `DOCS/CONTINUE_CHAT.md`.

**User decisions (2026-11-14, do not re-ask):**
- **F-5 TikTok on Android → in-app WebView fallback.** When TikTok refuses yt-dlp (403/429), load the post in a hidden in-app WebView (the platform WebView: no new dependency), take the video URL and the cookies/headers the real browser gets, and download **the quality the user chose** through the engine (or yt-dlp with those cookies). Never a different quality; if the WebView finds nothing, show the error. Accept: a JVM test for the URL/quality picking from a recorded TikTok page fixture; on the phone, the NASA TikTok (`@nasa/video/7706264639297850637`) at 576p completes (`ffprobe`), with the 403 forced first.
- **F-10 → torrents ON in release packages; i18n with Phase 13.** Release builds (`.deb`, portable, Windows, CI release job) enable the `torrent` feature; add librqbit and its dependencies to `NOTICES.md` (licence check with `cargo deny`), and run `torrent_ffi` in CI. Translations stay a Phase 13 task (its string pass); 12F adds no `.ts` work.

### P12F-6 Phase 12 review open items (PHASE_12_REPORT §9.3)
1. **Flaky `ffi_lifecycle::redownload_keeps_the_public_only_policy`** (~1 in 40 under load since Phase 9): capture the failing error code, find the race, fix it; prove with 50 consecutive runs of that binary under `cargo test --workspace` load.
2. **Signed update feed:** the desktop update checker trusts the GitHub Releases API over HTTPS with URL/tag checks only. Sign the feed (e.g. an Ed25519 signature over the release JSON, public key compiled in) and refuse unsigned or tampered feeds. A signature crate is a new dependency: **ask the user**. Test: a tampered feed, a feed signed with another key and an unsigned feed are refused.
3. **Real AppImage:** `appimagetool` + `linuxdeploy` (with the Qt plugin) are new tools: **ask the user**. The AppImage must start on a clean Ubuntu 24.04 container with Qt not installed.
4. **CI run + release job:** run `.github/workflows/ci.yml` on GitHub and paste the run link; add a tag-triggered release job that builds the `.deb`, the portable bundle, the extension zips and an APK **signed from repository secrets**, and writes `SHA256SUMS`. Install the CI-signed APK on the phone as an update of the previous CI-signed one.
5. **Windows:** as P12F-4 (desktop, NSIS installer and portable zip on Windows).
6. **Store listings:** Chrome Web Store, AMO and Edge listing texts, screenshots from `capture_screenshots`, and the privacy policy link.
7. **Packaging leftovers:** `build-deb.sh` must not modify the tracked `debian/DEBIAN/control` (build from a copy); real `Homepage:`; the package description must not name another product ("Internet Download Manager (IDM)"); document the glibc floor of the build host.
8. **Desktop Add URL:** the "extended site support (yt-dlp)" box is manual, so a YouTube/Facebook page link without it is downloaded as an HTML page. Tick it automatically for links yt-dlp supports (the quality must still be chosen), or ask.
9. **Extension, Facebook:** offer the inline DASH manifest's heights (1080p/720p/540p…) as rows next to HD/SD (merged by the desktop), and a real title (author + caption) instead of "Facebook video". Test on the live page in the user's Chrome.
10. **Android job list:** a failed yt-dlp worker job must leave a row with its error (today it disappears).

**Exit gate:** HANDOFF §3 passes with baselines held or raised; every P12F task ✅ was run on the platform it targets; `PHASE_12F_REPORT.md` (layout of PHASE_11_REPORT §1–§8) with pasted output; reviewed and merged by Claude Code. Only then does Phase 13 start.

---

# PHASE 12F-b: Phase 12F open findings
**Added 2026-11-15 (user decision): before Phase 13.** Antigravity implements on `phase-12fb-open-findings` from `main` (`04167ed`); Claude Code reviews on the phone, in Chrome and on the desktop. Source: `docs/reviews/PHASE_12F_REPORT.md` §9.2.

| ID | Task | Accept |
|---|---|---|
| P12Fb-1 | **Photo posts from the extension (O-1).** On an Instagram post with no `<video>` (photo, carousel, photo + music), show the DownloadForge button; build the items from the page's own JSON (`image_versions2`, `carousel_media`, music track) with the existing adapter; send each item (numbered for carousels, full size, the CDN's `stp=dst-…` decides the extension) with the browser's cookies and User-Agent. | Extension test with a recorded page; in the user's Chrome: `DfCzywPB9gC` (photo), `DfkkknjD6vm` (carousel), `Dfmz93XygN0` (photo + music) land in the desktop's General/Music folders with the right sizes. |
| P12Fb-2 | **Desktop Add URL for photo posts (O-1).** When yt-dlp says "There is no video in this post" for an Instagram link, the dialog says so and explains that photo posts are downloaded from the browser button (no Instagram session on the desktop); never a dead "Start download" button. | `desktop_units` test of the dialog state; desktop run. |
| P12Fb-3 | **Browser handoff keeps the browser's identity (O-4).** Every extension handoff sends `navigator.userAgent`; recorded request headers are found by URL across tabs (Chrome's `DownloadItem` has no `tabId`); after a successful handoff Chrome's entry is erased (`downloads.erase`). Optional: intercept clicks on direct file links before Chrome starts a download (IDM-like), with a fallback to Chrome if the desktop does not answer. | Extension tests; a test server that answers 403 unless the User-Agent matches the page's; in the user's Chrome a direct file link downloads in DownloadForge with no "Canceled" row. |
| P12Fb-4 | **Facebook menu (O-2).** Height rows also in the feed and on profile pages; a real title (author + caption) on the watch page; labels by the short side (1080p for 1080×1920). | Extension tests with recorded feed and watch pages; the user's Chrome. |
| P12Fb-5 | **Smaller gaps.** O-3 a real adaptive-refresh caller (browser refresh of an expired YouTube/SABR job) instead of the "type an audio URL" box; O-5 a plain file link on Android (e.g. `.txt`) goes to the engine, not a quality sheet; O-6 a playlist JSON in `download_ytdlp::parse` is refused again (or every entry is offered), never silently entry 1; O-8 the playlist button's count. | One test each that fails with its fix reverted; device/browser runs where they apply. |

Rules as in Phase 12F (no new crate/Gradle dependency/tool without asking; device, Chrome and Windows runs or 🟡; cited tests exist and fail with the fix reverted; no Co-Authored-By). Exit gate: HANDOFF §3 with baselines held (Rust 408/0/4, torrent 1, crash 50/50, extension 87, ctest 3/3 with `desktop_units` 68, Android 48).

**Status: ✅ Merged with fixes at review; R-9 (sponsored Facebook videos) open, O-9 🟡** (2026-11-20). Merged into `main` as `68ae8ba` (review fixes `3be10dd`). The review in Chrome, on the desktop and on the phone fixed 10 findings ([PHASE_12FB_REPORT.md §9](../../docs/reviews/PHASE_12FB_REPORT.md)): no music row on photo + music posts; Facebook feed replies (one JSON per line) dropped; tab titles and commenters as titles; DASH height rows refused by the bridge and downloaded at the top bandwidth; adaptive refresh opened the stream URL and refreshed any next job; the desktop photo check missed carousels, bypassed a manual proxy and was killed before yt-dlp answered; a disabled Start button looked active. Result: Rust 408/0/4; torrent 1; crash pass; extension 106; ctest 3/3 (`desktop_units` 75); Android 48; fmt/clippy clean; 30 mutants killed; no new dependencies; DF_ABI_VERSION = 13.

---

# PHASE 13: Design System and UI Redesign
**Status: 🟡 Nearly done (2026-11-25): desktop and extension merged into `main` (`0ae241d`, `ea02e12`); Android, accessibility and docs done on `phase-13-android`, merge after the user's check.** P13-0 ✅ (desktop `b0fc5ee`, extension `a8a2139`, Android `617edd1`: `Tokens.kt` + generated `df_tokens.xml`, Dark/Light/System, settings in SharedPreferences by user decision instead of DataStore, no colour outside the generated files on all three platforms); P13-1 ✅ (`f915945`, plus the Android in-app logo); P13-2 ✅ (`440281b`); P13-3 ✅ (the Antivirus scan window ❌, needs an engine event); P13-4 ✅ (`a8a2139`, Chrome check by the user); **P13-5 ✅** (`617edd1`, `76ab357`, `414958b`: every Mob* board, notification 1001 with Pause all, complete/failed notifications, two widgets, tablet layout from 600 dp, queue schedule; run on the user's phone: share flow, notification, widget, SHA-256 after pause/resume); **P13-6 ✅** (contrast test and nav-label fix, TalkBack names, Dark/Light/System on all three platforms, README with screenshots, `GRAPHICS_PIPELINE.md` §5); **P13-7 translations: dropped** (user decision 2026-11-25). Numbers on `phase-13-android`: see [PHASE_13_REPORT.md](../../docs/reviews/PHASE_13_REPORT.md) §10 (Android unit 87, 16 device tests, 51 mutants killed). Resume: `DOCS/CONTINUE_CHAT.md`.
**Added 2026-11-12 (user decision).** **Source of truth for the look:** the design canvas *DownloadForge Full Redesign* (https://claude.ai/artifact/DBdGgPqK6i7oyJeY2ffxkH, private to the owner). It holds 47 boards: design language, logo, browser button and menus, desktop window and every dialog, Android screens, and the empty, error and first-run states. Each task below names the boards it implements.
**Skills:** `native-design-system`, `idm-ui-recreation`, `connection-segment-visualizer`, `desktop-system-integration`, following [GRAPHICS_PIPELINE.md](../../GRAPHICS_PIPELINE.md) for every new asset.
**Supersedes:** the Cyber-Industrial palette in `desktop/src/AppTheme.cpp` and the "Cyber-Industrial dark or classic light" choice in P4-1. Appearance becomes **Dark / Light / System**.
**Depends on:** Phase 4 (desktop), Phase 6 (extension), Phase 10 (Android). It changes looks and layout only: no engine, FFI or IPC change, so `DF_ABI_VERSION` stays the same.

### Design decisions (fixed by the canvas)

| Topic | Decision |
|---|---|
| Colour | Indigo/violet theme in `oklch`: primary `oklch(0.5772 0.2129 274)`, accent `oklch(0.7037 0.1568 277.96)`. Dark background `oklch(0.2195 0.0077 285.74)`, light background `oklch(0.9940 0 0)`. Success stays green and warnings stay amber, because the theme has no colours for those. |
| Fonts | Google Sans Flex for text, Source Code Pro for speeds, sizes and URLs. Both are bundled (SIL OFL), so nothing loads from the network. |
| Shape | Corner radius 12 px (0.75 rem) on controls and cards, with a rounded main window. |
| Signature element | The segmented progress bar: one block per connection (filled = primary, active = light violet, waiting = border colour). |
| Logo | A globe with **DF** inside and a round download badge on the corner (option "O" on the canvas). At 16 px the letters drop out and the tray shows a plain globe with a badge. |
| Themes | Dark, Light and System on every surface. System follows the OS. |

| ID | Package | Contents | Accept |
|---|---|---|---|
| P13-0 | **Design tokens and theme engine** | One token file `design/tokens.json` (dark and light values, radius, fonts) and a generator script that writes `desktop/src/AppTheme.cpp` (Qt palette plus stylesheet), `extension/theme.css` and the Android `Theme.kt`. `oklch` is converted to sRGB at generation time, since Qt has no `oklch`. The theme is stored in QSettings, `chrome.storage` and DataStore. System follows `QStyleHints::colorScheme()`, `prefers-color-scheme` and `isSystemInDarkTheme()`. | A token-sync test fails when a generated file drifts from `tokens.json`. A contrast test fails below 4.5:1 for text pairs in both themes. A QtTest switches Dark, Light and System at runtime and checks the palette. No hard-coded hex colour remains in `desktop/src` outside the generated file (a grep test). |
| P13-1 | **Brand assets and logo** | `assets/branding/logo.svg` as the master. A script generates the app icon PNGs (16 to 512), the Windows `.ico`, the Linux hicolor sizes, the extension icons (16, 32, 48, 128), the Android adaptive icon (foreground and background layers) and a one-colour tray glyph. A simplified glyph without letters is used at 24 px and below. Board: *Logo*, *Tray states and app icon*. | The script produces every file from the master, and a second run changes nothing. `resources.qrc`, `manifest.json` and the Android manifest point at the new files. A screenshot check shows readable icons at 16 and 24 px. |
| P13-2 | **Desktop main window** | An IDM-style window: rounded frame, a sidebar tree (All, Unfinished, Finished, categories, queues), a pill-shaped **Add URL** button, an icon toolbar, a checkbox table with a mini segment bar per row, a disk-space card, and a speed footer. A narrow layout (under 760 px) collapses the sidebar. Empty state with the first-run hint. Boards: *Desktop main window*, *Desktop narrow window*, *Desktop empty state*. | QtTests for tree filtering, selection, the narrow breakpoint and the empty state. The ≤ 16 ms event-loop stall check from the Phase 4 gate still passes with 10 downloads running. |
| P13-3 | **Desktop dialogs and menus** | Restyle every dialog on the tokens: Add URL, File Info, Progress, Complete, Options (8 tabs, with an Appearance tab for Dark, Light and System), Scheduler, Batch, Site Grabber, Site Manager, Link Picker, Power countdown, Download failed, File exists, Refresh address, Category, Delete confirmation, Speed limiter, Antivirus scan, About, First run, the right-click menu, the tray menu and the tray states. The About dialog shows the real build version in place of the design's `[VERSION]` placeholder. | The screenshot harness captures each dialog in Dark and Light, and a reviewer checks them against the boards. The existing 56 `desktop_units` results still pass. Every dialog has accessible names and a working Tab order. |
| P13-4 | **Browser extension UI** | The floating download button with its states (idle, found, busy, error, disabled), the quality menu, the right-click and multi-link menus, the popup, the options page and the cookie permission prompt. The floating button lives in a Shadow DOM so page CSS cannot change it. Boards: *Browser: Download this video*, *Extension popup*, *Browser: right-click and multi-link*, *Floating button states*, *Extension options page*, *Cookies permission prompt*. | Extension tests cover the button state machine and the theme switch (the 66 existing tests still pass). Fixture pages with hostile CSS do not change the button. The manifest asks for no new permission except the optional cookies prompt. |
| P13-5 | **Android app UI** | A Material 3 theme built from the tokens, with dynamic colour off by default so the brand colours show. Screens: Downloads, Add, Detail, Queues, Settings (with Appearance and the folder and connections settings carried over from P10-2), Share-to-app sheet, empty and error states, and permission screens. Also the notification (progress, pause and cancel), a home-screen widget, and a two-pane tablet layout from 600 dp. Boards: all *Mobile* and *Android* boards. | Compose UI or screenshot tests for each screen in both themes. `./gradlew testDebugUnitTest` passes. A run on the user's phone over adb checks the notification, the widget and the share flow. The foreground notification ID stays 1001. |
| P13-6 | **Design QA and docs** | An accessibility pass (focus rings, keyboard use, TalkBack, contrast), Dark/Light/System parity on all three platforms, new strings added to the `.ts` files, and updated `GRAPHICS_PIPELINE.md`, README screenshots and `PROJECT_STATUS_AND_ROADMAP.md`. | Every Exit Gate item below passes, with output pasted into this phase's status line. |

**Exit Gate:** `tokens.json` is the only place a colour is defined (the grep test passes); the Standard verification commands pass; the screenshot set for Dark and Light matches the canvas on a clean user account; the logo appears in the app, tray, installer, extension and APK; the stall check stays ≤ 16 ms.

---

# PHASE 14: Open findings and release readiness
**Status: ⏳ Not started (added 2026-11-25, user request).** Everything left after Phase 13: the open findings from Phases 12F and 12F-b, the Antivirus window Phase 13 could not build, the first Windows run, release signing and CI. Claude Code implements it (the user asked), one session per row or two, each on its own branch from `main`, merged with the user's OK.
**Depends on:** Phase 13 merged (`phase-13-android`) and closed.
**Rules:** as Phase 13 (test-first, mutation checks, no new crate/npm package/Gradle dependency/tool without asking, no attribution lines, Windows/Chrome/phone runs or 🟡). An engine change needs a test in `crates/download-core/tests/integrity.rs`; an FFI change bumps `DF_ABI_VERSION` (13 → 14) and updates `include/downloadforge.h` and the C-ABI test.

| ID | Package | Contents | Accept |
|---|---|---|---|
| P14-0 | **Close Phase 13** | Merge `phase-13-android` after the user's phone check (`--no-ff`; the user pushes); plan status ✅, `PROJECT_STATUS_AND_ROADMAP.md` §0, `DOCS/INDEX.md`, transcript entry; check the CI and Packages runs on the pushed `main` (`gh run list`) and fix what fails on a branch. | Phase 13 ✅ everywhere; CI and Packages green on `main`, or each failure named with its fix. |
| P14-1 | **R-9: Facebook sponsored videos** ([PHASE_12FB_REPORT §9](../../docs/reviews/PHASE_12FB_REPORT.md)) | Ads play from a `blob:` with no permalink, so the extension shows only the generic row. Fix the requestId mismatch (`queryFacebookPage` sends `dffb_…`, the video is tagged `df_…`), replace the dead `extractFromReactFiber` fallback with a lookup in the page's own JSON for the ad's video id, and give the row the real title. | Extension fixture test with a saved ad page (no network); in the user's Chrome a sponsored video shows its quality rows. |
| P14-2 | **O-1: Instagram photo posts** ([PHASE_12F_REPORT §9](../../docs/reviews/PHASE_12F_REPORT.md)) | Extension: a photo/carousel button on photo-only posts built from the page JSON (`image_versions2`, `carousel_media`; the adapter already parses them), sent with the browser's cookies. Desktop Add URL: a "Photo post: sign-in needed, use the browser button" state instead of a dead Start button. | Extension tests with saved photo and carousel pages; desktop QtTest for the state; in the user's Chrome a photo post downloads every image. |
| P14-3 | **Antivirus scan window** (board *Antivirus*) | The engine reports its post-download scan (started, finished, result) as an event; FFI event and ABI 14; desktop window per the board, opened from the progress/complete flow. | Engine test of the event order (scan after the SHA-checked file is final); C-ABI test; QtTest of the window in Dark and Light; screenshot in `docs/reviews/media/phase14/`. |
| P14-4 | **First Windows run** (P9, P12F-4) | Build and test the desktop on Windows: the CI Windows job runs ctest and `desktop_units`, the installer from `packages.yml` installs, starts and downloads; the bridge registers for Chrome. A Windows machine or VM from the user if CI cannot show the GUI. | CI Windows job green; a run log or screenshots from a real Windows session, or the item stays 🟡 with what is missing. |
| P14-5 | **Release signing and packages** (O-9, P12F-6) | Ask the user for each tool or crate first: a signature crate for the update feed, `appimagetool`/`linuxdeploy` for a real AppImage; APK keystore and other repository secrets set by the user; a signed release APK from CI (the phone's release app was signed with a throwaway key: uninstall first, which clears its list). | Signed APK installs on the phone; update feed signature verified by a test; AppImage starts on a clean account. |
| P14-6 | **Security housekeeping** | Store Git credentials in a credential helper. Revoke any exposed tokens. | Verify remote URLs contain no credentials without printing their values. |

**Exit gate:** HANDOFF §3 with baselines held (Rust 410/0/4, extension 124, ctest 5/5, `desktop_units` 117, Android 87 unit + 16 device tests) and every row ✅ or 🟡 with the user's reason.

---

## Appendix A: IDM Feature Parity Checklist (feature → phase)

| IDM feature | Phase | | IDM feature | Phase |
|---|---|---|---|---|
| Dynamic segmentation (fixed and correct) | 0 | | Categories with folders and auto-sort | 0 (map), 4 |
| Up to 32 connections | 0 | | Options dialog | 4 |
| Resume after pause, restart or crash | 0, 1 | | Download File Info dialog | 4 |
| Error recovery and retry | 0 | | Download Complete dialog | 4 |
| Speed limiter | 3 | | Download progress dialog with connection bars | 0, 4 |
| Max connections per server | 3 | | Sortable table, context menu, search | 4 |
| Content-Disposition names | 3 | | Tray, notifications, sounds | 4 |
| Duplicate handling | 3 | | Themes and languages | 4, 13 |
| Refresh download address | 3 | | Queues (several, named) | 5 |
| Checksums | 3 | | Scheduler (daily/weekly, start/stop) | 5 |
| Antivirus hook | 3 | | Synchronization queue | 5 |
| HTTP/2 | 3 | | Shutdown, sleep, exit when done | 5 |
| HLS (incl. AES-128, live) | 7 | | Browser takeover with file-type rules | 6 |
| MPEG-DASH | 7 | | Alt-key bypass, excluded sites | 6 |
| FTP / FTPS | 7 | | Download panel for web video | 0 (stable), 6 |
| Proxy / SOCKS | 7 | | "Download all links" | 6 |
| Basic, Digest and NTLM auth | 0 (Basic), 7 | | Batch download with wildcards | 8 |
| YouTube and other video sites | 7 | | Import/export lists | 8 |
| MP3 conversion and subtitles | 7 | | Clipboard monitoring | 8 |
| Site Manager (secure) | 7 | | Drop-target window | 8 |
| Torrent (extra) | 7 (optional) | | Site Grabber | 8 |
| Windows installer | 9, 12 | | Command line | 8 |
| Linux packages | 12 | | Auto-update | 12 |

## Appendix B: Agent Prompt Template (one task at a time)

```text
Task: <ID, e.g. P0-B1> from DOCS/DownloadForge_Master_Implementation_Plan.md.
Read first: AGENTS.md, DOCS/INDEX.md, the task's Gap ref in DOCS/DownloadForge_Gap_Analysis_Report.md,
and the listed skills in .agents/skills/.
Rules: query graphify first; change only the listed files unless you justify it; write the failing
test first, then the fix; run the Standard verification commands; paste real output; do not
mark the task done without its Accept criterion passing; update graphify; one atomic commit.
Report: files changed, tests run with counts, remaining risks.
```

## Appendix C: Traceability

| Source | Covered by |
|---|---|
| Gap Report §2.1–2.5 (engine) | P0-B1…B5, P0-C1…C7 |
| Gap Report §2.6 (persistence) | Phase 1 |
| Gap Report §2.7 (FFI and scheduler) | P0-C5, C6, P0-D1…D7, Phase 5 |
| Gap Report §2.8 (desktop) | P0-E1…E11, Phase 4 |
| Gap Report §2.9 (security) | P0-F1…F6, P7-5 |
| Gap Report §2.10 (extension) | P0-G1…G3, Phase 6 |
| Gap Report §0.5 (original plan compliance) | Phase 2 (M4), Phase 10 (M11), Phase 12 (M14), P0-H5 |
| Gap Report §6 (doc claims) | P0-H1…H3 |
| Design canvas "DownloadForge Full Redesign" (47 boards, 2026-11-12) | Phase 13 (P13-0…P13-6) |
| Original Plan M2–M3 (reverse-engineering lab) | Evidence comes from the P0-T1 testkit fault modes plus `docs/reverse-engineering/` notes added per feature as each phase begins |
| Skills roster in AGENTS.md §2 | Each phase lists the skills it uses; each SKILL.md links back here |
