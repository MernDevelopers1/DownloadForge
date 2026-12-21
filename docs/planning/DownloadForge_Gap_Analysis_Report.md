# DownloadForge: Gap Analysis Report

> Historical snapshot. Paths beginning with `downloadforge/` refer to this repository. Check [current instructions](../../AGENTS.md) and [phase reports](../reviews/) before acting on earlier findings.

**Date:** 2026-11-04
**Compares:** DownloadForge (`downloadforge/`, HEAD `d8681c5`), Internet Download Manager 6.43 (the `Sample/idman643build16.exe` reference) and `awesome-downloader-main/`
**Inputs:** `docs/planning/DownloadForge_Complete_Implementation_Plan.md` (the original plan given to Antigravity), `DOCS/rea_idm_reverse_engineering_chat.md`, `DOCS/DownloadForge_Full_Chat_Transcript.md` (15 Antigravity turns), `PROJECT_STATUS_AND_ROADMAP.md`, and a direct review of the source code
**Goal:** a general-purpose download manager like IDM that can download anything from the internet.
**Next:** the fix-and-complete plan is in [DownloadForge_Master_Implementation_Plan.md](DownloadForge_Master_Implementation_Plan.md). A map of all docs is in [INDEX.md](INDEX.md).

---

## 0. Executive Summary

| Area | Verdict |
|---|---|
| Architecture: Rust engine, C-ABI, Qt desktop, MV3 extension | ✅ Sound. The crate boundaries are correct and no web tech remains in the desktop app. |
| Instagram, TikTok and YouTube SABR media capture | ✅ / 🟡 Most of the chat went here. It works, but each site has its own fragile scraping code. |
| **Core HTTP engine (the "IDM" part)** | 🔴 **Not production-safe.** Two confirmed data-corruption bugs, no retry, a 30 s total timeout and no persistence. |
| General-purpose IDM features | 🔴 About 25–30 % done. Options dialog, speed limiter, crash recovery, batch/grabber, FTP, proxy, clipboard monitoring and categories-by-folder are all missing. |
| Windows support | 🔴 Packaging scripts exist, but the bridge to desktop IPC is Unix-only and paths are hard-coded to this machine. |
| Tests | 🟡 They pass (26 Rust + 39 Chrome + 39 Firefox), but they only test easy cases. None of them would have caught the corruption bugs. |
| Status documents | 🔴 Several "✅ Complete" claims are not true in the code (see §6). |

> **Bottom line:** the project is a well-structured **media-grabber prototype**. It is not yet a general-purpose IDM-class download manager. Fix §2 (engine correctness) before adding anything else. Every other feature depends on the engine writing correct bytes.

---

## 0.5 Compliance with the Original Implementation Plan

The original plan (`DownloadForge_Complete_Implementation_Plan.md`) defined 16 phases, with milestones M0–M14. Its central rules were:
- "**Security and correctness before feature breadth**" (§1.2)
- "Browser integration: **implement only after the desktop download path is stable**" (§17)
- "Do not begin full downloader implementation until… behavioral specifications and architecture contracts are approved" (§24)

The project was built in roughly the **reverse order**. Browser and site-specific media capture came first, and the engine's correctness, persistence and segmentation acceptance tests were never met.

### 0.5.1 Phase-by-phase status
| Plan phase / milestone | Required deliverables | Status | What exists |
|---|---|---|---|
| **M0 Governance** (§5.1) | `AGENTS.md`, `CLAUDE.md`, `GEMINI.md`, `docs/architecture/{system-architecture, component-boundaries, ffi-boundaries}.md`, `docs/decisions/` (ADRs), `docs/agent-workflows/`, `docs/security/` | 🟡 | `AGENTS.md` and `GEMINI.md` only. **No `CLAUDE.md`, no `docs/` tree, no ADRs, no threat model.** |
| **M1 Skills** (§5.2) | 10 foundation `downloadforge-*` skills, curated from upstream, with recorded provenance, plus a discovery test | 🟡 | 32 skills in `.agents/skills/` (plus `graphify` at user level), but under different names (`rust-core-engine` and so on). The plan's planning, agent-workflow, behavioral-specification and documentation skills are missing. No provenance record and no validation run. |
| **M2 Reverse-engineering lab** (§6) | `docs/reverse-engineering/inventory/feature-matrix.md`, experiment and observation templates, a controlled test-server plan, evidence rules | 🔴 | **Not created.** `extracted/` holds a single DLL (`idmcchandler2_64.dll`). There are no reports, no Ghidra or REA output, and no experiments. The REA chat's workflow (7z extraction, then `rea inspect` with Ghidra) was never carried out. |
| **M3 Behavioral specs** (§7) | Evidence-linked specs for HTTP, segmentation, state machine and UX, plus a register of unresolved questions | 🔴 | **Not created.** Behaviour was built from assumptions, which the plan forbids ("never report an unobserved IDM behavior as fact"). |
| **M4 Architecture contracts** (§8) | Command, event and error contract; persistence ownership; threat model; cancellation and shutdown policy; ADRs | 🔴 | Only `downloadforge.h`. There is no written contract, and the error codes are not structured (every failure becomes `DF_ERR_ENGINE` or status 6). |
| **M5 Interop POC** (§9) | Rust↔C++ **and Rust↔Kotlin (JNI)** | 🟡 | Rust↔C++ is done (`test_c_abi.cpp`). **Rust↔Kotlin was never started.** |
| **Crate `download-api`** (§3.1) | Stable commands, events, result types and error codes, kept separate from the FFI | 🔴 | **Not created.** The FFI crate (1,613 lines) mixes the API, orchestration and business logic, which goes against §3.1 ("keep [FFI] isolated from core business logic"). |
| **M6 Single-stream engine** (§10) | Acceptance tests: malformed responses fail safely; UI calls never block | 🔴 | Malformed or 200-on-Range responses are accepted (§2.2). `block_on` runs on the UI thread (§2.7). |
| **M7 Persistence and crash recovery** (§11) | Schema and migrations, recovery after restart, "incomplete files never reported as completed", disk-full errors surfaced | 🔴 | No persistence (§2.6). Corrupted files **are** reported as Complete (§2.1, §2.2), and disk-full is ignored (§2.5). |
| **M8 Segmentation** (§12) | "No byte ranges overlap", "malformed Content-Range rejected", "failed segment retried", "falls back safely", byte-for-byte match | 🔴 | **Every one of these acceptance tests fails** (reproduced in §2.1 and §2.2). |
| **Queue and scheduler** (§13) | Priorities, retry and backoff, duplicate handling, **injectable clock** with deterministic tests | 🔴 | Data structures only. No clock, no priorities, no retry, no duplicate handling (§2.7). |
| **M9 Windows desktop** (§14) | Qt app with Win32 adapters, settings, accessibility, installer prototype | 🔴 | The bridge does not compile on Windows. There is no settings UI and no accessibility work. |
| **M10 Linux desktop** (§15) | XDG integration, packaging, clean install, upgrade and uninstall tests | 🟡 | `.deb` and tarball exist. Paths are hard-coded, and no clean-environment install tests were run. |
| **M11 Android** (§16) | Kotlin, Jetpack Compose, JNI bridge, foreground service, recovery after process death | 🔴 | **Not started at all.** No `android/` directory, no JNI crate, no Kotlin code. This is a whole target platform from the plan. |
| **M12 Browser** (§17) | Validate sender identity and message schema, least privilege, **user confirmation**, URL and redirect validation in the engine | 🟡 | Works, but there is no confirmation step (all downloads are taken over), the IPC has no authentication, and there is no SSRF check in the engine. |
| **M13 Hardening** (§19) | Failure injection, disk-full, cancellation-race, crash and restart tests, performance measurements | 🔴 | None of these exist. |
| **M14 CI and release** (§20) | GitHub Actions for Rust, C++, Qt and Android, dependency and license audits, signed artifacts with checksums | 🔴 | **No `.github/workflows`.** No checksums or signing. |

### 0.5.2 Plan rules that were broken
| Plan rule | Where it was broken |
|---|---|
| §1.2 "Security and correctness before feature breadth" | Six Instagram-only turns were done before the engine passed basic integrity tests. |
| §8 "UI updates never block on network work" | `block_on` is called from the Qt thread ([download-ffi/src/lib.rs:226](../../crates/download-ffi/src/lib.rs#L226), `:417`, `:530`). |
| §8 "A crash must not silently mark incomplete data as complete" | Corrupted output is marked **Complete** (§2.1, §2.2). |
| §8 "One authoritative job state owner" | Job state is split between the engine's `Vec<DownloadJob>`, the FFI's `active_jobs`, `adaptive_jobs` and `sabr_jobs`, and the Qt table. The SQLite table is never used. |
| §3.3 "Treat SQLite as the authoritative source for persisted download metadata" | SQLite is never written for downloads. |
| §3.2 "Never implement an alternative HTTP/segmentation engine in C++" | HLS is handled in C++ by running FFmpeg directly ([MainWindow.cpp:783-939](../../desktop/src/MainWindow.cpp#L783-L939)), outside the Rust engine. |
| §6.3 Redact credentials and private URLs before committing | Needs checking: debug logs (`eprintln!`) print full URLs that can contain CDN tokens. |
| §22 "Agents must not claim unrun tests passed" | The transcript reports three different Rust test counts (22, 25, 25), and the roadmap says "87/87". Today's real count is 26 + 39 + 39. |
| §1.1 "Do not bypass… access controls or website restrictions" | **Needs a policy review.** The YouTube SABR path reuses captured PoTokens, and the Instagram path reads React Fiber internals. Decide and document (in an ADR) whether this is inside the plan's §1.1 boundary and the sites' terms. |

### 0.5.3 What this means
1. **Android** is part of the original product scope and is 0 % done. If Android is still a goal, build the `download-api` crate and a JNI-friendly API **now**, before the FFI grows further. Otherwise, record in an ADR that Android has been dropped.
2. The plan's **Phase 2–3 evidence workflow was skipped entirely.** For a general-purpose downloader, the fastest route back is a **controlled test-server suite** (plan §7.3 and §12) that covers every segmentation and HTTP edge case in the plan. That suite is exactly what would have caught §2.1–2.5.
3. Recommended order, following the plan:
   - fix M6–M8 (engine correctness, persistence, segmentation acceptance tests)
   - then M4 (`download-api` contract and ADRs)
   - then the scheduler (§13)
   - then M9 (Windows)
   - then M11 (Android)
   - then CI (M14)
   - and only then more sites.

---

## 1. What the Antigravity Chat Accomplished (Turns 1–15)

| # | Turn topic | Result | What the code shows |
|---|---|---|---|
| 1 | Move the engine to pure Rust (remove Node) | Planned in two phases | ✅ Done. There is no `node_modules` and no `.mjs` in `bridge/`. |
| 2, 6 | Graphify graph, git hooks, "graph-first" rules | Done | ✅ `graphify-out/` exists and the rules are in AGENTS.md. |
| 3, 8–12 | Instagram: 68-item list, 818 B files, missing audio, wrong reel on scroll | Fixed across 6 turns | 🟡 Works, but depends on Meta CDN path heuristics (`/m78/`, `/m366/`, `efg` decoding) and **React Fiber internals**. It will break whenever Instagram ships a new build. |
| 4 | TikTok 193 KB files: strip browser `Range`, add CDN headers, route media through the Rust engine | Done | ✅ But see bug §2.3, which can cause the same symptom again. |
| 5 | Atomic commits and `.gitignore` | Done | ✅ The working tree is clean. |
| 7 | Native Rust SABR crate (`download-sabr`: UMP and prost) | Done | 🟡 Builds and is unit-tested, but has **no resume, no retry and no real-network test**. |
| 13–14 | Stop showed an error, stuck at 100 %, Pause button added | Fixed | 🟡 Fixed the symptoms. The cause underneath is bug §2.1 (segments overrun their range), and network failures now show as **"Paused"** instead of an error with a retry. |
| 15 | Transcript export | Done | ✅ |

**Pattern seen in the chat:** about 80 % of the effort went into **one site (Instagram)**. The general engine (retry, timeouts, persistence, speed limiting) was never revisited after the first commit. The "100 % hang" and "Stop shows error" fixes treated symptoms that come from the engine issues in §2.

---

## 2. Errors and Bugs Found (Verified)

> **Phase 0 resolution (branch `phase-0-stabilization`, 2026-11-04).** Each bug below is fixed and covered by a test that failed before the fix:
>
> | Bug | Fix commit | Proving test(s) |
> |---|---|---|
> | §2.1 split overrun | `bdcf849` | `integrity::dynamic_split_of_inflight_segment`, `…_under_throttle_16_conns`, `dynamic_chunker::test_claim_respects_end_after_split` |
> | §2.2 Range ignored | `bdcf849` | `integrity::server_ignores_range` |
> | §2.3 1-byte probe | `bdcf849` | `integrity::head_blocked_probe_size` |
> | §2.4 30 s timeout | `bdcf849` | `lifecycle::pause_resume_cycles_are_byte_exact` (multi-second transfers), idle timeout in engine |
> | §2.5 no retry / errors as Paused / write errors | `bdcf849` | `integrity::connection_drops_are_retried`, `transient_503_is_retried`, `permanent_404_fails`, `lifecycle::failure_emits_error_not_complete`, `unwritable_destination_is_an_error` |
> | §2.6 no persistence | open | **Phase 1** |
> | §2.7 speed, double start, `block_on`, mux, zeroed pause, split cap | `bdcf849`, `ab6afca` | `lifecycle::progress_events_are_throttled_and_speed_is_sane`, `ffi_lifecycle::*` (6), `dynamic_chunker::test_splits_beyond_initial_connection_count` |
> | §2.7 scheduler never fires | open | **Phase 5** |
> | §2.8 desktop bugs | `042f75d` | `desktop_units` (paths, IPC buffer, categories), end-to-end smoke test |
> | §2.9 IPC auth, SSRF, hard-coded paths, URL leaks | `cb891fe`, `042f75d` | `lifecycle::browser_jobs_cannot_reach_local_network`, `policy::*`, bridge `ipc::*`, `desktop_units::tokenAuthentication` |
> | §2.9 Windows bridge build | code done, **unverified** | needs a Windows target/toolchain (Phase 9 CI) |
> | §2.9 plain-text passwords | open | **Phase 7** (OS keyring) |
> | §2.10 duplicated extension, stale Firefox manifest | `5923729` | `extension/manifests.test.cjs` |

Severity: 🔴 Critical (data loss or corruption) · 🟠 High (feature broken) · 🟡 Medium

### 🔴 2.1 Dynamic re-splitting corrupts files. *Confirmed by a reproduction.*
- **Where:** [engine.rs:195-255](../../crates/download-core/src/engine.rs#L195-L255) and [segment.rs:67-80](../../crates/download-core/src/segment.rs#L67-L80)
- **Cause:**
  1. When a fast worker finishes, `split_largest_active_segment()` shrinks a *running* segment's `end`.
  2. The running worker's HTTP request still asks for the **old** end, and it stops only at the `bytes_expected` it computed when it started.
  3. So it keeps writing bytes that now belong to the new segment into its own `.part` file. The overlap is duplicated, and the file is assembled larger than it should be and corrupted.
- **Reproduction:** 8 MiB file, 2 connections, second segment served slowly. The engine reported **Complete**, but the output was **11,485,184 bytes instead of 8,388,608** and not identical to the source. The scratch harness is outside the repo.
- **Why this matters:** dynamic splitting is the main IDM feature, and it is the code path that corrupts data. AGENTS.md rule §3.4 (byte-for-byte integrity) is violated.
- **Fix:** each worker must re-read its segment's current `end` from the chunker on every chunk and stop at that limit (truncating the last chunk). Write with `seek` + `write_at` into one preallocated file instead of appending `.part` files, so an overrun cannot shift any data. After assembly, check that the final length equals `total_bytes`.

### 🔴 2.2 A server that ignores `Range` corrupts files. *Confirmed by a reproduction.*
- **Where:** [download-http/src/lib.rs:201-204](../../crates/download-http/src/lib.rs#L201-L204)
- **Cause:** a **200 OK** reply to a request with `start > 0` is accepted as if it were a 206. This happens when the server ignores `Range`, or when `If-Range` fails because the file changed. The full body, starting at byte 0, is then written into the middle of the file.
- **Reproduction:** the engine reported **Complete**, with 8,927,885 bytes instead of 8,388,608.
- **Fix:** when `start > 0`, require a 206 and check that `Content-Range` matches the requested start and end. On a 200, reset the job to a single connection from byte 0. Awesome-downloader already checks this.

### 🔴 2.3 The probe sets the file size to 1 byte when HEAD is blocked
- **Where:** [download-http/src/lib.rs:148-157](../../crates/download-http/src/lib.rs#L148-L157)
- **Cause:** the `GET Range: bytes=0-0` fallback gets back a 206 with `Content-Length: 1`. The code reads `Content-Length` *before* `Content-Range: bytes 0-0/N`, so `total_bytes = 1`. This happens on CDNs that block HEAD, including some TikTok, Instagram and S3 setups.
- **Effect:** a 1-byte "complete" file, or a tiny truncated one. This is the same kind of symptom as the 193 KB and 818 B bugs in the chat.
- **Fix:** on a 206, take the size from the part of `Content-Range` after the `/`.

### 🔴 2.4 A 30-second total request timeout kills large or slow downloads
- **Where:** [download-http/src/lib.rs:73](../../crates/download-http/src/lib.rs#L73), `.timeout(Duration::from_secs(30))`
- **Cause:** reqwest's `timeout` covers the **whole response body**, not just the connection. Any segment that takes more than 30 s fails. That includes any large file, or any download on a slow connection.
- **Fix:** use `connect_timeout(15 s)` plus a read-idle timeout (for example 30–60 s without bytes), and no total limit.

### 🔴 2.5 No retry, and network errors are shown as "Paused"
- **Where:** [engine.rs:265-267](../../crates/download-core/src/engine.rs#L265-L267) and [engine.rs:365-381](../../crates/download-core/src/engine.rs#L365-L381); [download-ffi/src/lib.rs:1025-1047](../../crates/download-ffi/src/lib.rs#L1025-L1047)
- **Cause:**
  - A failed segment just ends its worker. There is no retry or backoff, `Retry-After` is ignored, and other workers do not take over the segment.
  - The engine then returns `EngineError::Cancelled`. The FFI layer treats that as a user pause, so no error is ever shown.
  - Chunk write errors are also ignored (`let _ = part_file.write_all(...)`, [engine.rs:225](../../crates/download-core/src/engine.rs#L225)). A full disk produces a "successful" corrupt file.
- **Fix:**
  - Retry each segment up to 4–8 times with exponential backoff (honour 408, 429, 5xx and `Retry-After`). This is IDM's "connection retry" setting.
  - Add separate `EngineError::Network` and `EngineError::Io` variants, and report them as status 6 with a real error message.
  - Propagate write errors.

### 🔴 2.6 Nothing is persisted, so a restart or crash loses every download
- **Where:** [download-storage/src/lib.rs:42-55](../../crates/download-storage/src/lib.rs#L42-L55)
- **Cause:** the `downloads` table is created, but there is **no INSERT, UPDATE or SELECT for it anywhere**. Jobs live only in `RwLock<Vec<DownloadJob>>`, so closing the app throws away the download list and all resume state. The `.part` files become orphans.
- **Effect:** the claims "SQLite crash recovery" and "instant resume" are false. The `crash-recovery-verification` skill has nothing to work on.

### 🟠 2.7 Other engine and FFI problems
| Problem | Location | Effect |
|---|---|---|
| Speed is calculated as `total_downloaded / this_worker_elapsed` | [engine.rs:231-233](../../crates/download-core/src/engine.rs#L231-L233) | The speed shown is wrong: too high on resume and different per worker. |
| No guard against starting the same job twice | [download-ffi/src/lib.rs:673-682](../../crates/download-ffi/src/lib.rs#L673-L682) | Double-clicking Resume runs two sets of workers that append to the same parts, which corrupts the file. |
| `df_download_add*` / `df_probe_url` use `block_on` on the **Qt GUI thread** | [download-ffi/src/lib.rs:226](../../crates/download-ffi/src/lib.rs#L226), `:417`, `:530` | The UI freezes for up to 4 × 30 s while a slow server is probed. |
| FFmpeg muxing runs synchronously inside a Tokio task | [download-ffi/src/lib.rs:871](../../crates/download-ffi/src/lib.rs#L871) | It blocks a runtime worker thread. |
| Pause or Stop on SABR sends `downloaded=0`, `percent=0` | [download-ffi/src/lib.rs:744-755](../../crates/download-ffi/src/lib.rs#L744-L755) | Progress disappears from the UI, and SABR cannot resume. |
| Segments are capped by **count** (`segments.len() >= 16`), not by active connections | [dynamic_chunker.rs:57](../../crates/download-core/src/dynamic_chunker.rs#L57) | After 16 splits there is no more acceleration, so the tail of the download runs on one connection. |
| Scheduler `start_at` and `stop_at` are stored, but nothing acts on them | [scheduler.rs](../../crates/download-core/src/scheduler.rs) | Scheduled queues never start. |
| `on_job_completed()` is never called | the FFI layer never calls it | Queues do not advance to the next job, and power actions (shutdown, sleep) **never fire**. |

### 🟠 2.8 Desktop (Qt) problems
| Problem | Location |
|---|---|
| Download folder is hard-coded to `/path/to/Downloads` | [MainWindow.cpp:654-659](../../desktop/src/MainWindow.cpp#L654-L659), `:805` |
| Parts folder is hard-coded to `/tmp` and the project path | [MainWindow.cpp:178-183](../../desktop/src/MainWindow.cpp#L178-L183) |
| **Options** is just a message box with fixed text | [MainWindow.cpp:427-430](../../desktop/src/MainWindow.cpp#L427-L430) |
| **Delete Completed** does nothing; it only resets the filter | [MainWindow.cpp:422-425](../../desktop/src/MainWindow.cpp#L422-L425) |
| **Stop All** stops only jobs that have a status dialog or are HLS; browser-started jobs keep running | [MainWindow.cpp:396-406](../../desktop/src/MainWindow.cpp#L396-L406) |
| Delete: no confirmation, no "also delete file" option, `.part` files left behind | [MainWindow.cpp:408-420](../../desktop/src/MainWindow.cpp#L408-L420) |
| IPC reads `readAll()` and splits on newlines with no buffer for partial lines, so large SABR payloads split across reads are **silently dropped** | [MainWindow.cpp:543-545](../../desktop/src/MainWindow.cpp#L543-L545) |
| Downloads from the browser are always in the category "Video"; there is no auto-category by file extension | [MainWindow.cpp:555](../../desktop/src/MainWindow.cpp#L555), `:581` |
| Downloads from the browser get no progress dialog, and double-clicking them does nothing | `onDownloadDoubleClicked` |
| HLS: progress is stuck at a fake 50 %, Pause kills FFmpeg, and Resume does nothing because the engine does not know the job id | [MainWindow.cpp:871-885](../../desktop/src/MainWindow.cpp#L871-L885), `:507` |
| Error text is always "Connection closed or remote server rejected byte range request", whatever the real cause | [MainWindow.cpp:256-258](../../desktop/src/MainWindow.cpp#L256-L258) |
| Tray icon paths are relative (`assets/branding/...`), so the icon breaks unless the app is started from the repo folder | [MainWindow.cpp:305](../../desktop/src/MainWindow.cpp#L305) |
| No QSettings or any other saved settings: column widths, window position and last folder are all lost | (none in the code) |

### 🟠 2.9 Security and cross-platform problems
| Problem | Location |
|---|---|
| IPC socket is a fixed `/tmp/downloadforge.sock` with no auth token, so **any local process or user can queue downloads to any path** | [MainWindow.cpp:522](../../desktop/src/MainWindow.cpp#L522), [download-bridge/src/main.rs:103-121](../../crates/download-bridge/src/main.rs#L103-L121) |
| Bridge uses `tokio::net::UnixStream` with no `cfg(windows)` path, so **the bridge will not compile on Windows**. The NSIS installer packages a binary that cannot be built. | [download-bridge/src/main.rs:121](../../crates/download-bridge/src/main.rs#L121) |
| Path to the GUI is hard-coded to this machine | [download-bridge/src/main.rs:90-97](../../crates/download-bridge/src/main.rs#L90-L97) |
| **SSRF protection does not exist.** The roadmap claims it, but `validate_url` only checks the scheme and embedded credentials; there are no private-IP or loopback checks | [protocol.rs:83-98](../../crates/download-bridge/src/protocol.rs#L83-L98) |
| Site Manager passwords are stored in **plain text** in SQLite (the roadmap says "secure vault") | [download-storage/src/lib.rs:56-62](../../crates/download-storage/src/lib.rs#L56-L62) |
| `Content-Disposition` filename is never read, so normal file downloads get names from the URL path (for example `download?id=123`) | (not implemented) |

### 🟡 2.10 Extension problems
- `extension-chrome/` and `extension-firefox/` are **full copies** of each other, kept in sync by hand. One fix in the chat was missing from Firefox until it was copied over. Use one source tree with a build step that emits both manifests.
- The Instagram code depends on React Fiber internals and CDN path guesses (`/m\d{2}/` is treated as audio), so it will break without warning on any Meta update.
- `downloads.onCreated` takes over **every** browser download. There is no list of monitored file types, no minimum size, no "Alt-click to skip" and no list of excluded sites (IDM has all of these).
- No `cookies` API permission. Cookies are only captured from `onBeforeSendHeaders` of requests the page has already made, so a direct link to a file behind a login may arrive without its cookies.

---

## 3. Module Status Matrix

Legend: ✅ Done · 🟡 Partial or buggy · 🔴 Not created

### 3.1 Rust crates
| Module | Status | Notes |
|---|---|---|
| `download-core` dynamic chunker | 🟡 | The algorithm exists. **It corrupts files** (§2.1). |
| `download-core` engine, worker pool | 🟡 | No retry, idle timeout, write-error handling or double-start guard. |
| `download-core` state machine | 🟡 | The enum exists. Transitions are not enforced or persisted, and Error is never emitted for network failures. |
| `download-core` scheduler | 🟡 | Data structures only. No timer, no queue advance, power actions never fire. |
| `download-core` muxer (FFmpeg) | ✅ | Mux and MP3 extraction work. Runs synchronously. |
| `download-http` | 🟡 | Probe, Range, If-Range and Basic auth. Has §2.2, §2.3 and §2.4. No proxy, Digest/NTLM, FTP or HTTP/3. |
| `download-files` | 🟡 | Filename sanitizing, unique paths, assembly. No preallocation or random-access writes, no length check, no checksums. |
| `download-storage` | 🟡 | Only site credentials are stored. **Downloads, queues and settings are not.** |
| `download-sabr` | 🟡 | UMP and protobuf parsing, fetching, muxing. No resume or retry, and only unit tests. |
| `download-bridge` | 🟡 | Native messaging works. Unix-only IPC, no auth, no SSRF filter. |
| `download-ffi` | 🟡 | 30+ exports. Calls `block_on` on the UI thread, and some progress events contain zeros. |
| **Token-bucket speed limiter** | 🔴 | Not created, although skill #8 requires it. |
| **Crash recovery / reconcile** | 🔴 | Not created (skill #22). |
| **Checksum / integrity verification** | 🔴 | Not created (AGENTS §3.4). |
| **HLS native assembly** (parallel .ts, AES-128) | 🔴 | It only runs FFmpeg as a subprocess. Skill #15 calls for native assembly. |
| **MPEG-DASH (.mpd) assembler** | 🔴 | Not created. |
| **FTP / FTPS / SFTP** | 🔴 | Not created. |
| **Proxy (HTTP / SOCKS5 / system)** | 🔴 | Not created. |
| **Settings / config store** | 🔴 | Not created. |
| **Duplicate URL detection** | 🔴 | Not created. |

### 3.2 Desktop (Qt)
| Component | Status | Notes |
|---|---|---|
| ToolbarView | ✅ | 11 actions. Some lead to stubs. |
| CategoryTreeView | 🟡 | Filtering only. No folder for each category and no auto-categorize. |
| DownloadsTableView | 🟡 | Columns and colours. No sorting, multi-select, context menu, column customization or search. |
| SegmentVisualizerWidget | ✅ | |
| AddDownloadDialog | 🟡 | Single URL only. No batch, no clipboard pre-fill, no filename/size probe before starting. |
| DownloadStatusDialog | 🟡 | Only shown for downloads added by hand. No speed-limiter tab and no "on completion" tab. |
| SchedulerDialog | 🟡 | The UI exists, but the engine never acts on its settings. |
| SiteManagerDialog | ✅ | Passwords stored in plain text. |
| **Options / Preferences dialog** | 🔴 | Not created. This is the biggest UI gap. |
| **Download Complete dialog** (Open, Open folder, Open with) | 🔴 | Not created. |
| **Batch download / URL pattern dialog** | 🔴 | Not created. |
| **Grabber / site spider** | 🔴 | Not created. |
| **Speed limiter UI** | 🔴 | Not created. An icon exists (`tb-speed-limiter.png`) but nothing uses it. |
| **Import / export URL lists** | 🔴 | Not created. |
| **Clipboard monitor** | 🔴 | Not created. |
| **Drop-target window** (drag a link onto a floating box) | 🔴 | Not created. |
| **Right-click menu on rows** (Open, Open folder, Copy URL, Refresh address, Properties) | 🔴 | Not created. |
| **"Refresh download address"** for expired links | 🔴 | Not created. |
| **Command-line interface** (`downloadforge --add URL`) | 🔴 | Not created. |
| **Single-instance guard** | 🔴 | Not created. The socket file is simply deleted at startup, so a second instance takes it over. |
| **Autostart on login / XDG autostart** | 🔴 | Not created. |
| **i18n / translations** | 🔴 | Not created. |
| **Light (classic IDM) theme** | 🔴 | Not created. Dark only. |

### 3.3 Extension, packaging and tests
| Component | Status | Notes |
|---|---|---|
| Interception of normal browser downloads | 🟡 | Takes over everything. No file-type, size or site filters. |
| Floating video button and quality menu | 🟡 | Works on YouTube, Instagram, TikTok and Twitter. Choosing the quality is limited. |
| Context menus | ✅ | "Download with…" and "Find links on page". |
| "Download all links" picker (selected text or page) | 🟡 | The links are collected, but there is no picker UI in the desktop app. |
| Linux packaging (.deb, tarball) | 🟡 | The .deb is built. The bundled binaries are old, and hard-coded paths are baked in. |
| Windows NSIS | 🔴 | The script exists, but the bridge cannot compile on Windows (§2.9). |
| AppImage | 🟡 | Only a tarball. No real `.AppImage` is produced. |
| Auto-update | 🔴 | Not created. Awesome-downloader has one. |
| `tests/` end-to-end suite | 🔴 | Only `test_c_abi.cpp`. No mock server tests for splitting, 200-ignores-Range, slow segments, keep-alive, resume after restart, or SHA-256 checks. |

---

## 4. Feature Comparison: IDM vs Awesome-Downloader vs DownloadForge

✅ has it · 🟡 partial · ❌ missing

| Feature | IDM 6.43 | Awesome-DL | DownloadForge |
|---|:-:|:-:|:-:|
| **Engine** | | | |
| Multi-connection (up to 32) | ✅ | ✅ (static) | ✅ |
| Dynamic re-segmentation | ✅ | ❌ | 🟡 (corrupts files, §2.1) |
| Resume after pause | ✅ | ✅ | 🟡 (in memory only) |
| Resume after app restart or crash | ✅ | ✅ | ❌ |
| Automatic retry and error recovery | ✅ | ✅ (4× backoff) | ❌ |
| Validate 206 / Content-Range | ✅ | ✅ | ❌ |
| Speed limiter (global and per download) | ✅ | ✅ (global) | ❌ |
| Max connections per server | ✅ | ❌ | ❌ |
| Content-Disposition filenames | ✅ | ✅ | ❌ |
| Redirect handling with stripping of auth headers | ✅ | ✅ | 🟡 (reqwest default) |
| HTTP / HTTPS | ✅ | ✅ | ✅ |
| FTP / FTPS | ✅ | ❌ | ❌ |
| Proxy (HTTP, SOCKS, system) | ✅ | ❌ | ❌ |
| Basic, Digest and NTLM auth (Site Manager) | ✅ | ❌ | 🟡 (Basic only) |
| Checksum verification | 🟡 (via plugin) | ❌ | ❌ |
| Duplicate download detection | ✅ | ✅ | ❌ |
| Refresh an expired download address | ✅ | ❌ | ❌ |
| Antivirus scan after download | ✅ | ❌ | ❌ |
| **Media** | | | |
| HLS (.m3u8) | ✅ | ✅ (native, resumable) | 🟡 (FFmpeg subprocess, no resume) |
| MPEG-DASH (.mpd) | ✅ | ❌ | ❌ (only Instagram-specific) |
| YouTube | ✅ | ✅ (SABR + yt-dlp) | 🟡 (SABR only, no resume) |
| Separate video and audio muxing | ✅ | ✅ | ✅ |
| Convert to MP3 | ✅ | ✅ | 🟡 (FFI only, no UI) |
| Sites: Instagram, TikTok, X, Facebook, Vimeo | ✅ (generic) | 🟡 (X only) | 🟡 (IG, TikTok, X) |
| Generic yt-dlp fallback for 1000+ sites | n/a | ✅ | ❌ |
| **Browser integration** | | | |
| Take over normal downloads | ✅ | ✅ | ✅ |
| Monitored file-type list and minimum size | ✅ | ❌ | ❌ |
| Skip interception with a modifier key or site list | ✅ | ❌ | ❌ |
| Floating "Download this video" panel | ✅ | ✅ | ✅ |
| Context menu ("Download with…", "Download all links") | ✅ | ✅ | ✅ / 🟡 |
| Chrome, Edge, Brave, Firefox | ✅ | ✅ | 🟡 (Linux only) |
| **Organization and automation** | | | |
| Categories with a folder for each and auto-sorting by extension | ✅ | ✅ | ❌ |
| Multiple named queues | ✅ | 🟡 | 🟡 (no timer) |
| Scheduler (daily or weekly, start and stop time) | ✅ | 🟡 (once) | ❌ (UI only) |
| Synchronization queue (periodic re-check for updated files) | ✅ | ❌ | ❌ |
| Action after queue ends (shutdown, sleep, exit, hang up) | ✅ | ❌ | ❌ (never runs) |
| Batch download with wildcards (`file[01-99].zip`) | ✅ | 🟡 (list only) | ❌ |
| Import or export a URL list | ✅ | ✅ | ❌ |
| Clipboard monitoring | ✅ | ❌ | ❌ |
| Site Grabber (spider) | ✅ | ❌ | ❌ |
| Drop-target window | ✅ | ❌ | ❌ |
| Command line (`idman /d URL /p /f /n /a /s`) | ✅ | ❌ | ❌ |
| **UI** | | | |
| Options dialog (General, Connection, Save to, Downloads, Proxy, Sounds, Dial-up) | ✅ | ✅ | ❌ |
| Download progress dialog with connection bars | ✅ | ✅ | ✅ (manual adds only) |
| Download Complete dialog (Open, Open folder) | ✅ | ✅ | ❌ |
| Sortable, multi-select table and search | ✅ | ✅ | ❌ |
| Tray and notifications | ✅ | ✅ | ✅ |
| Sounds for each event | ✅ | ❌ | 🟡 (completion only) |
| Languages | ✅ | ❌ | ❌ |
| Auto-update | ✅ | ✅ | ❌ |
| Windows installer | ✅ | ✅ | 🔴 (cannot be built) |
| Linux | ❌ | 🟡 | ✅ |

**Takeaway:** DownloadForge is ahead of awesome-downloader on dynamic segmentation (once it is fixed), Instagram and TikTok handling, the Site Manager and native performance. It is **behind awesome-downloader** on engine robustness, which awesome-downloader already gets right:
- retry
- checking every 206 response
- saved downloads and restart recovery
- speed limiter
- Content-Disposition filenames
- an Options dialog
- batch download and import/export
- HLS that can resume
- duplicate detection

These are the first things to port. Port the behaviour, not the Electron code.

---

## 5. Feature List for a General-Purpose IDM-Class Manager (Prioritized Roadmap)

### P0: Engine correctness (blocker, do first)
1. Workers respect the segment's current `end` after a split. Use one preallocated file with random-access writes instead of appending `.part` files (§2.1).
2. Require a 206 with a matching `Content-Range` when `start > 0`, and fall back to a single connection on a 200 (§2.2).
3. Read the probe size from `Content-Range` (§2.3).
4. Replace the 30 s total timeout with a connect timeout plus a read-idle timeout (§2.4).
5. Retry each segment with backoff and `Retry-After`. Add real `Network` and `Io` error states, and propagate write errors (§2.5).
6. Guard against starting the same job twice. Calculate speed from a global sliding window.
7. **Mock-server test suite** in `downloadforge/tests/`:
   - slow segment
   - server that ignores Range
   - HEAD blocked
   - keep-alive
   - mid-stream drop
   - 429 with Retry-After
   - file changed (If-Range)
   - disk full
   - restart and resume

   Every test checks the result with SHA-256.

### P1: Persistence and lifecycle
8. Write jobs, segments, status, headers (encrypted) and the validator to the `downloads` table on every state change and every N seconds of progress.
9. On startup, load the table and compare it with the `.part` files on disk (skill #22). Interrupted jobs become "Paused" and can be resumed.
10. Settings store (SQLite `settings` table or QSettings). Remove **every** hard-coded path and use `QStandardPaths` / XDG / `%LOCALAPPDATA%`.
11. Use the `Content-Disposition` filename. Add duplicate detection and an "if the file exists" policy (rename, overwrite or ask).

### P2: Core IDM features
12. **Options dialog** with these tabs:
    - General: browser integration, file types to intercept, minimum size, excluded sites
    - Save to: a folder for each category
    - Connection: max connections, connections per server, speed limit
    - Proxy
    - Sounds
    - Notifications
13. **Token-bucket speed limiter**, global and per download, plus a quick toggle in the status bar.
14. **Categories:** auto-assign by extension, with a folder for each category.
15. **Scheduler that actually runs:**
    - a tick task in the engine, with daily or weekly start and stop times
    - advance the queue when a job finishes
    - power actions (shutdown, sleep, exit) after the queue ends, with a cancellable countdown dialog
16. **Download Complete dialog** (Open, Open folder, Open with, "don't show again").
17. Table: sorting, multi-select, right-click menu (Open, Open folder, Copy URL, Redownload, Refresh address, Properties) and search.
18. Delete Completed, Stop All and Delete (with an option to also delete the file) working properly.
19. A progress dialog for **every** download, not only manual ones.

### P3: "Download anything"
20. **Native HLS assembler:** parallel segments, AES-128 decryption, resume per segment, live and VOD detection.
21. **Native MPEG-DASH (.mpd) assembler**, which also replaces the Instagram CDN guesswork.
22. **Optional yt-dlp backend**, the same approach awesome-downloader uses, as a fallback for 1000+ sites. Run it as a subprocess so it never links into the core. It is far more maintainable than code for each site.
23. **FTP/FTPS** support, possibly via `suppaftp`; SFTP is optional.
24. **Proxy:** HTTP, HTTPS, SOCKS5 and the system proxy.
25. Digest and NTLM auth. Store Site Manager passwords in the OS keyring (libsecret or Windows Credential Manager).
26. **Batch download** (`file[001-120].jpg`), **import/export** of URL lists, **clipboard monitor**, **drop-target window**.
27. **Site Grabber (spider):** set depth, file-type filters and limits on which sites to follow.
28. **Refresh download address:** when a link expires, ask the browser for a fresh URL and keep the downloaded bytes.
29. Synchronization queue: periodic HEAD checks, then download again if the file changed.
30. Optional SHA-256, MD5 or CRC check after download, plus an optional antivirus hook.
31. Torrent and magnet links (an IDM extra; low priority, possibly via `librqbit`).

### P4: Cross-platform, security and distribution
32. Bridge to desktop IPC:
    - use `QLocalServer` with a socket path for each user (Linux `$XDG_RUNTIME_DIR`, Windows named pipe)
    - require an auth token
    - add `cfg(windows)` code in the bridge
33. A real SSRF and path filter in the bridge:
    - block loopback, link-local and private addresses unless the user allows them
    - never accept a destination directory from the browser
34. Single-instance guard, a CLI (`downloadforge --add URL --dir … --start`) and autostart on login.
35. Extension:
    - one source tree that builds both Chrome and Firefox
    - monitored file types, a modifier key to skip, an excluded-sites list
    - an optional `cookies` permission
36. Windows NSIS build tested in CI, a real AppImage, auto-update, and code signing.
37. i18n (Qt Linguist), a classic light theme and per-event sounds.

### P5: Items from the original plan that are not yet covered
38. `download-api` crate with a versioned command, event and error contract, plus ADRs in `docs/decisions/` (plan §3.1, §8).
39. **Android app:**
    - Kotlin + Compose
    - a JNI bridge to the same Rust engine
    - a foreground service
    - recovery after process death (plan §16)
40. CI with GitHub Actions: Rust, C++, Qt and Android builds and tests, `cargo audit`, license checks, release checksums (plan §20).
41. Reverse-engineering evidence lab: a feature matrix and experiment records (plan §6–7). The controlled test-server suite in item 7 can double as the evidence base.

---

## 6. Documentation Claims vs Reality

| Claim (in `PROJECT_STATUS_AND_ROADMAP.md` or the transcript) | Reality |
|---|---|
| "87 / 87 Tests Passing", "25/25", "22/22" | The transcript gives three different Rust counts. **Today: 26 Rust + 39 Chrome + 39 Firefox all pass.** The tests do not cover the failing cases in §2. |
| "SQLite ACID persistence… crash recovery and instant resume" | The `downloads` table is never written or read (§2.6). |
| "URL sanitization, **SSRF protection**" | Only the scheme and embedded credentials are checked (§2.9). |
| "Securely stores username, password" | Stored in plain text. |
| "Time-triggered execution (`start_at`, `stop_at`)", "Shutdown PC" | Stored but never executed (§2.7). |
| "Windows NSIS installer" complete | The bridge cannot compile on Windows. |
| "Ensures all connections remain 100 % saturated until the very last byte" | Splits stop after 16 segments, and splitting corrupts files (§2.1). |
| "All code… 100 % written, verified, and tested" | Options, speed limiter, batch, grabber, recovery, FTP and proxy do not exist. |
| "SABR… Zero Node dependencies" | ✅ True. |
| "Graphify auto-update via git hooks" | ✅ True. |

**Recommendation:** update `PROJECT_STATUS_AND_ROADMAP.md` to show the real ✅, 🟡 and 🔴 status from §3, so future agent sessions (Antigravity or Claude) do not build on wrong assumptions.

---

## 7. Suggested Next Three Milestones

1. **M1, "Correct bytes" (P0):** the fixes in §2.1–2.5 plus the mock-server SHA-256 suite. Exit criteria: all of these pass, each checked with SHA-256:
   - a 1 GiB file with 16 connections and a throttled server
   - a server that ignores Range
   - a HEAD-blocked CDN
   - a dropped connection mid-download
2. **M2, "Survives restart" (P1 + items 12–15):** persistence and reconcile, a settings store, the Options dialog, the speed limiter, category folders and a working scheduler.
3. **M3, "Download anything" (P3):** native HLS and DASH, a yt-dlp fallback, batch, clipboard and import, FTP, proxy. After that, the Windows build (P4).
