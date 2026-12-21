# DownloadForge: Comprehensive Project Status & Detailed Roadmap

> **Document Version:** 1.0.0  
> **Workspace:** `/run/media/.../IDM CLONE IN NATIVE/downloadforge/`  
> **Target Audience:** Core Developer (with MERN Stack context & analogies)  
> **Status Summary (2026-11-25, Phase 13):** Phases 0–12, 12F and 12F-b merged; Phase 13 (design system and redesign) merged for the desktop and the extension (`main` = `ea02e12`) and done for Android on `phase-13-android` (merge after the user's check; translations dropped by the user). Phase 13 report: [PHASE_13_REPORT.md](docs/reviews/PHASE_13_REPORT.md). Earlier state below: verified 2026-11-20, after the Phase 12F-b review. Plan: [Master Implementation Plan](docs/planning/DownloadForge_Master_Implementation_Plan.md). Audit: [Gap Analysis Report](docs/planning/DownloadForge_Gap_Analysis_Report.md).

---

## 0. Verified Status (source of truth)

> This section replaces the claims further below wherever they disagree. Plan: [Master Implementation Plan](docs/planning/DownloadForge_Master_Implementation_Plan.md). Audit: [Gap Analysis Report](docs/planning/DownloadForge_Gap_Analysis_Report.md).

### Test suites (real output)

| Suite | Command | Result |
|---|---|---|
| Rust workspace (unit + integration, incl. persistence, recovery, and crash tests) | `cargo test --workspace` | **408 passed, 0 failed, 4 ignored** at the Phase 12F-b merge, as at the Phase 12F merge (one rare load-dependent flake seen at the 12F-b review: `streams_restart::dash_resumes_after_a_restart_without_refetching_finished_segments`, 0/40 afterwards; the `redownload_keeps_the_public_only_policy` flake is fixed: its cause was the active-duplicate shortcut ignoring `public_only`, 0/96 under load) (`large_256mib_32_connections` and `crash_recovery_50_iterations` pass with `-- --ignored`; two real-keyring tests are run by hand) |
| Crash recovery stress test (SIGKILL gate) | `cargo test --release --test crash_recovery -- --ignored crash` | **50/50 passed (0 failed)** (97.9 s at the Phase 12F-b review) |
| 256 MiB 32-connection throughput | `cargo test --release --test integrity large_256mib_32_connections -- --ignored` | passes in **3.17 s** on this machine |
| Browser extension (single shared source) | `cd extension && npm test` | **106 passed, 0 failed** (Phase 12F-b review) |
| Desktop Qt unit tests + C++ ABI test | `ctest --test-dir desktop/build` | **3/3 passed** (c_abi, desktop_units, packaging_linux); `desktop_units` Totals: 75 passed (offscreen, `HOME` sandboxed) |
| Android | `packaging/android/build-apk.sh`; `cd android && ./gradlew --no-watch-fs testDebugUnitTest`; device tests with `am instrument` on the user's phone | Phase 13 (`phase-13-android`, 2026-11-25): **87 unit passed**, 16 Compose/device tests on the phone (every screen in Dark and Light, widgets, notifications, list reload), device run in [PHASE_13_REPORT §9.5](docs/reviews/PHASE_13_REPORT.md). Before: APK built; **48 passed** (routing, quality popup, Instagram media, fallback format, playlists, TikTok WebView, type folders); Phase 12F device run: playlist at 720p with `kill -9` mid-batch, "This video" vs whole playlist, TikTok 576p via the WebView with a forced 403, type folders ([PHASE_12F_REPORT §9](docs/reviews/PHASE_12F_REPORT.md)); Phase 12 device run: signed release APK starts (after F-A), YouTube 360p/144p merged, Instagram reel/photo/carousel, Facebook 540p merged, release update keeps jobs ([PHASE_12_REPORT §9.4](docs/reviews/PHASE_12_REPORT.md)); Phase 11 device run: YouTube/Facebook via the engine, TikTok via the yt-dlp fallback ([PHASE_11_REPORT §10](docs/reviews/PHASE_11_REPORT.md)); device run: downloads SHA-256-checked, pause/resume, process death resumes, share is public-only ([PHASE_10_REPORT §10.3](docs/reviews/PHASE_10_REPORT.md)) |
| Lint / format | `cargo clippy --workspace --all-targets -- -D warnings` (also `--features torrent`, and `--target x86_64-pc-windows-gnu -p download-core -p download-bridge -p download-ffi`), `cargo fmt --all -- --check` | clean, run with the exact commands shown |

Before the Phase 12F-b review the counts were 408 Rust, 97 extension, 70 `desktop_units` and 48 Android (the review added 0, 9, 5 and 0). Before the Phase 12F review the counts were 399 Rust, 85 extension, 64 `desktop_units` and 39 Android (the review added 9, 2, 4 and 9). Before the Phase 12 review the counts were 373 Rust, 79 extension and 59 `desktop_units` (the review added 6, 1 and 1; Android 27 → 29). Before the Phase 10 review the counts were 352 Rust tests (the review added 2); before Phase 10 they were 340 Rust tests and 54 QtTest results (Phase 10 added 12 Rust tests and 11 QtTest results, bringing totals to 352 Rust and 65 QtTest); before the Phase 9 review the counts were 332 Rust tests and 65 extension tests (the review added 8 and 1); before the Phase 8 review they were 305 Rust tests and 50 QtTest results (the review added 22 and 2); before the Phase 7 review the counts were 263 Rust tests and 44 QtTest results; before Phase 7 they were 180 Rust tests, 58 extension tests and 40 QtTest results; before the Phase 6 review the counts were 179 Rust tests, 50 extension tests and 38 QtTest results; before Phase 6 they were 174 Rust tests; before the Phase 5 review the counts were 165 Rust tests (the review added 9); before Phase 5 they were 156 Rust tests; before Phase 4 they were 148 Rust tests; before Phase 3 they were 109 Rust tests; before Phase 2 they were 92 Rust tests; before Phase 1 they were 72 Rust tests; before Phase 0 they were 26 Rust tests. Full phase review reports: [PHASE_7_REPORT.md](docs/reviews/PHASE_7_REPORT.md), [PHASE_8_REPORT.md](docs/reviews/PHASE_8_REPORT.md), [PHASE_9_REPORT.md](docs/reviews/PHASE_9_REPORT.md), [PHASE_10_REPORT.md](docs/reviews/PHASE_10_REPORT.md), [PHASE_11_REPORT.md](docs/reviews/PHASE_11_REPORT.md), [PHASE_12_REPORT.md](docs/reviews/PHASE_12_REPORT.md), [PHASE_12F_REPORT.md](docs/reviews/PHASE_12F_REPORT.md), [PHASE_12FB_REPORT.md](docs/reviews/PHASE_12FB_REPORT.md). DF_ABI_VERSION is 13.

### Phase 12F-b task status (open findings; merged 2026-11-20 as `68ae8ba`)

Antigravity implemented it on `phase-12fb-open-findings`; the review (Chrome, desktop, phone) fixed 10 findings and left R-9 open ([PHASE_12FB_REPORT.md §9](docs/reviews/PHASE_12FB_REPORT.md)). Live now: Instagram photo, carousel and photo + music from the extension; the desktop Add URL photo-post state; Facebook height rows and real titles in the feed and on the watch page (not on sponsored videos, R-9); the browser's User-Agent on handoff with no "Canceled" row; adaptive refresh from the job's own page (tests; no expired job for a live run). 30 mutants killed. Still on the user: Windows, CI run, signing (O-9).

### Phase 12F task status (functionality completion; merged 2026-11-15 as `bf89da7`)

Antigravity implemented it on `phase-12f-functionality`; the review (phone, Chrome, desktop) fixed 19 findings and left 9 open ([PHASE_12F_REPORT.md §9](docs/reviews/PHASE_12F_REPORT.md)). The extension's playlist button never reached the desktop (no bridge action) and never showed; batches did not survive a crash on desktop or Android; the TikTok WebView fallback never ran on the phone; the long-standing redownload flake was a real `public_only` bug. Added at the user's request: IDM-style type folders (desktop, Android), GNOME's "Open with" chooser, working Open/Open folder in the Download complete window.

| Task | Status |
|---|---|
| P12F-1 Playlists | ✅ desktop, Android, extension (device/Chrome runs) |
| P12F-2 Photo posts (desktop, extension) | ❌ open (O-1): no extension button on photo-only posts; desktop needs an Instagram session |
| P12F-3 Quality choice everywhere | ✅ (🟡 photo posts) |
| P12F-4 Windows | 🟡 not run on Windows |
| P12F-5 TikTok WebView, sounds | ✅ (phone) |
| P12F-5 torrents in packages | ✅ scripts; 🟡 CI never run |
| P12F-5 adaptive refresh, duplicate Ask, F-9 parity | 🟡 |
| P12F-6 | item 1 ✅ (flake fixed), 6, 7, 8 ✅; 2, 3, 4, 5 🟡 (user decisions/CI/Windows); 9 🟡 (Facebook rows only on the watch page); 10 🟡 |

### Phase 12 task status (CI, packaging and release; merged 2026-11-14 as `871c529`)

Antigravity implemented it on `phase-12-release`; the review fixed 12 findings ([PHASE_12_REPORT.md §9](docs/reviews/PHASE_12_REPORT.md)), among them a release APK that crashed at launch, MP3 for every desktop quality, a pre-selected quality, an empty file finished as complete (HEAD `Content-Length: 0`), and a Facebook menu that read nothing from facebook.com.

| Task | Status |
|---|---|
| P12-0.1 Android HD (ffmpeg merge) | ✅ (phone) |
| P12-0.2 yt-dlp jobs in the Android list | ✅ completed jobs; 🟡 failed jobs leave no row |
| P12-0.3 Extension Facebook/Instagram menus | ✅ after the review (Chrome); Facebook per-height rows 🟡 |
| P12-0.4 Desktop Add URL quality | ✅ after the review (desktop run) |
| P12-1 CI | 🟡 never run |
| P12-2 Linux packages | `.deb` ✅; AppImage 🟡 (portable bundle only) |
| P12-3 Windows packages | 🟡 not run on Windows |
| P12-4 Auto-update | ✅ HTTPS feed with checks; 🟡 not signed |
| P12-5 Legal, privacy, releasing | ✅ |
| P12-6 Signed release APK | 🟡 local signing + update smoke ✅; no CI signing |
| P12-7 Device tests | ✅ |
| Store listings | ❌ → Phase 12F |

Open items: PHASE_12F_REPORT.md §9.2 (O-1…O-9).

### Phase 10 task status (Phase 9 carry-overs, Android)

Antigravity implemented it on `phase-10-android`.

| Package | Status | Notes |
|---|---|---|
| P10-0 Phase 9 leftovers | ✅ (Linux) | All 12 items from PHASE_9_REPORT §9.3 resolved: per-user installer scope, allowed-ids.json sync, FTP 421 atomic floor, Basic auth connect target check, sanitized_url roundtrip with % and ftps, MockProxy forwarding, async proxy password loading in df_engine_create, Site Manager stale response guard, DASH Retry-After date parsing and tests, ffi_lifecycle flake root-cause fixed. (Commit `3e8908e`). |
| P10-1 crates/download-jni | ✅ | UniFFI binding crate on top of download-api. Cross-compiled via cargo ndk for arm64-v8a and x86_64. Off-thread runtime management with safe Drop guard. Native test suite passes 3/3. |
| P10-2 Kotlin/Compose app UI | ✅ | Jetpack Compose app UI with Cyber-Industrial theme, state filter tabs, multi-connection segment visualizer, Add Download dialog, and Speed Throttle dialog. |
| P10-3 Foreground Service & Scheduler | ✅ | Persistent foreground service with ongoing download notification (ID 1001), speed readout, and pause/cancel actions. WorkManager CoroutineWorker for scheduled download queues. |
| P10-4 Scoped Storage (SAF / MediaStore) | ✅ | Scoped storage using MediaStore.Downloads under /Download/DownloadForge for Android 10+ (API 29+) with legacy fallback. SQLite downloads.db as source of truth. |
| P10-5 Share URL to DownloadForge Intent | ✅ | ACTION_SEND (text/plain) handler with strict public-only enforcement (Contract A5.15) rejecting loopback/private IPs, deduplication against active jobs, and foreground service handoff. |
| P10-6 Local Debug APK & JVM Tests | 🟡 | Local debug APK (app-debug.apk, 31 MB) generated and verified with unstripped native libs; JVM tests pass 3/3. Marked 🟡 because physical hardware / emulator execution is unavailable in headless Linux environment. |

### Phase 9 task status (Phase 8 carry-overs, Windows)

Antigravity implemented it on `phase-9-windows`. An independent review on 2026-11-11 fixed 14 findings (13 of 14 scripted mutations caught; the survivor is documented): [PHASE_9_REPORT.md §9–§10](docs/reviews/PHASE_9_REPORT.md). Merged into `main`.

| Package | Status | Notes |
|---|---|---|
| P9-0 Phase 8 leftovers | ✅ (Linux) | FTP 421 shrink (now atomic, with a test that fails on the old code); proxy host validated on save (IPv6 accepted, garbage refused) and fail-closed for yt-dlp too; keyring calls off the caller's thread (blocking pool, ordered proxy writes); HLS/DASH backoff, `Retry-After`, cancel; a real "Allow Basic over unencrypted HTTP" field; `sanitized_url` via `url`; testkit drop guard; SABR public-only on every redirect; blocked-at-probe jobs persist (deleted jobs no longer come back); extension-less links probed once. Open items: PHASE_9_REPORT §9.3 → P10-0. |
| P9-1 Windows build | 🟡 | Rust cross-compiles and passes clippy for `x86_64-pc-windows-gnu`. No MSVC + Qt desktop build; nothing run on Windows. |
| P9-2 Pipe, toasts, Run key, icons | 🟡 | Code is in place behind `Q_OS_WIN`/`cfg(windows)`, but no Windows compile of the desktop has happened. |
| P9-3 Native-messaging registry keys | 🟡 | Installer and in-app repair (HKCU). The Linux side was fixed at review (the tests had overwritten the user's real manifests). |
| P9-4 Win32 power actions | 🟡 | `TOKEN_PRIVILEGES`/`BOOLEAN` layout fixed and tested on Linux; not run on Windows. |
| P9-5 NSIS installer | 🟡 | Required files are now required (it shipped the bridge as the app); needs a Windows desktop build and a clean-VM test. |

### Phase 8 task status (Bulk and power-user tools)

Antigravity implemented it on `phase-8-power-tools`. An independent review on 2026-11-09 fixed 20 findings (23 of 24 scripted mutations caught; the one survivor is triple-guarded and its replacement was caught mutation checks): [PHASE_8_REPORT.md §9–§10](docs/reviews/PHASE_8_REPORT.md). Merged into `main`.

| Package | Status | Notes |
|---|---|---|
| P8-0a Instagram inline DASH | ✅ | Fixed at review: the real extension sends no base URL, and the parser refused that. Now SHA-256 tested without a base URL; public-only enforced; survives a restart; regex parsing gone; bridge protocol v2. |
| P8-0b SABR refresh from browser | ✅ | Fixed at review: `df_download_add_sabr` continues an unfinished job of the same video (also after a restart); the desktop starts it. |
| P8-0c Phase 7 leftovers (§9.3) | 🟡 | Done: yt-dlp proxy (password in a private config file), FTPS session reuse, the FTP URL password in the keyring, segment retry. Also 401-after-redirect: the right host's login, cookies dropped across hosts, `If-Range` kept. **Open → P9-0:** FTP 421 concurrency step, proxy host validation, keyring calls off the UI thread, retry backoff, Basic-over-http opt-in UI. |
| P8-1 Batch download | ✅ | Wildcards `[001-250]`, `[a-z]`, step. Bounded before allocation; real queue names. |
| P8-2 Import and export | ✅ | .txt/.lst/.csv and JSON. Untrusted lists: only http(s)/ftp(s), the directory column ignored, public-only. |
| P8-3 Clipboard monitor | 🟡 | Follows `general.monitor_clipboard` and the monitored extensions; public-only. **Open → P9-0:** browser interception of links without an extension. |
| P8-4 Drop-target window | ✅ | Dropped links are public-only and start at once. |
| P8-5 Site Grabber (spider) | ✅ | Asynchronous FFI (callback); public-only; depth, same-domain, type/include/exclude filters, page/file limits, delay, RFC 9309 robots.txt; detects files behind extension-less links by Content-Type. |
| P8-6 CLI | ✅ | `downloadforge --add URL [--dir] [--name] [--queue] [--start] [--silent]`, both cold start and forwarded over the IPC. |
| P8-7 Global hotkeys | ⏭ | Optional, not done. |

### Phase 7 task status ("Download anything" protocols)

Antigravity: P7-1, P7-2; Claude Code: fixes to both, P7-3 … P7-10. Independently reviewed on 2026-11-08: 19 findings fixed, 23/23 mutation checks caught ([PHASE_7_REPORT.md §9–§10](docs/reviews/PHASE_7_REPORT.md)). Merged into `main`.

| Package | Status | Notes |
|---|---|---|
| P7-1 HLS | ✅ | Native, AES-128 (IV per segment, fixed at review), byte ranges (206 required), EXT-X-MAP; resumes after restart; uses the engine's proxy (fixed at review); live = snapshot (Phase 11) |
| P7-2 DASH | ✅ | Whole presentation; BaseURL chain, `r=-1`, SegmentBase fixed at review; no track doubled on resume; never overwrites; multi-period refused |
| P7-3 FTP/FTPS | ✅ | In-house Tokio client; multi-connection REST; resume; Site Manager logins; PASV address ignored |
| P7-4 Proxy | ✅ | HTTP/HTTPS/SOCKS5, bypass list, system (env); FTP via SOCKS5; public-only checked through proxies |
| P7-5 Auth + keyring | ✅ | Basic/Digest/NTLMv2 answered from the Site Manager; passwords in the OS keyring (Secret Service) |
| P7-6 yt-dlp | ✅ | Optional resolver; the engine downloads |
| P7-7 Conversion | ✅ | MP3/M4A with bitrate + title, remux, WebVTT → SRT; YouTube subtitles |
| P7-8 Adapters | ✅ | Registry with health checks; Instagram registered |
| P7-9 Refresh | 🟡 | yt-dlp jobs refresh expired URLs keeping bytes; SABR browser refresh not done |
| P7-10 Torrents | ✅ | `torrent` feature (off by default), no listening port |
| Exit gate: Instagram regex DASH | 🔴 → Phase 8 | P8-0a (bridge protocol v2 + `df_download_add_dash_manifest`), first task of Phase 8 |

### Phase 6 task status (Browser integration parity)

Reviewed and fixed on 2026-11-06 (11 findings, [PHASE_6_REPORT.md §9](docs/reviews/PHASE_6_REPORT.md)).

| Package | Status | Notes |
|---|---|---|
| P6-1 Interception rules & bypass | ✅ | Rules come from the engine settings (`file_types.*`, `general.browser_integration`) over the bridge; proved from a saved `downloads.db` to the extension decision. Alt-click exempts the next download only, and only for trusted clicks. Bypassed downloads stay in the browser. Limits: the file type comes from the URL or early filename; the minimum size applies only when the browser knows the size. |
| P6-2 Optional confirmation | ✅ | A browser click over IPC opens Download File Info and adds nothing until confirmed (now tested). |
| P6-3 In-memory cookies | ✅ | Optional `cookies` permission, granted from the popup toggle; `cookies.getAll` for direct links without captured context; memory only. |
| P6-4 Link picker dialog | ✅ | Extension/regex filters, select/deselect/invert. Picked links keep `public_only` (fixed at review). |
| P6-5 Floating grabber panel | 🟡 | M4A audio choice, fullscreen check, hide on this site with undo in the popup (works on Firefox after review). Subtitle option is a disabled placeholder (P7-7). |
| P6-6 Bridge validation & versioning | ✅ | `protocolVersion = 1` both ways; typed parsing in the bridge, `validateBridgeMessage` in the extension; a host without a version is shown as a mismatch. |
| P6-7 Packaging & single-source IDs | ✅ | `extension/allowed-ids.json`; the drift test checks every bridge manifest and script fallback list. `npm run package` builds unsigned zips locally; nothing uploaded or signed. |
| P6-8 Instagram adapter | ✅ | `extension/siteAdapters/instagram.js` behind `enabled`; tested through the production function on a redacted fixture (progressive and DASH). |
| P6-FFI ABI v8 & adaptive refresh | 🟡 | `df_download_refresh_adaptive` keeps the policy (fixed at review) for a prepared job. No caller yet, and a job whose probe failed cannot be refreshed: Phase 7 (P7-9). |

**Also fixed at review:** the desktop crashed (double free) when it quit with a bridge connected; this had been there since Phase 0.

### Phase 5 task status (Queues, scheduler and automation)

Reviewed and fixed on 2026-11-06 (15 findings, [PHASE_5_REPORT.md §9](docs/reviews/PHASE_5_REPORT.md)).

| Package | Status | Notes |
|---|---|---|
| P5-1 Clock trait | ✅ | `SystemClock` / `TestClock`; no `sleep` in scheduler tests |
| P5-2 Scheduler tick | ✅ | Local time (desktop keeps the UTC offset current); daily/weekday/overnight/once windows proved minute by minute over a week; stop time pauses running jobs; manual Start/Stop beat the window; midnight is a valid time |
| P5-3 Queue advancement | ✅ | Every real finish advances the queue (also deleted, unstartable or hand-started jobs); "queue finished" fires once per run, with or without a power action |
| P5-4 Power actions | 🟡 | Countdown dialog; Linux logind via `zbus` (approved by the user); Exit quits the app; failures reported. Tests use the mock only (by design). Windows not supported until Phase 9. |
| P5-5 Synchronization queue | ✅ | Periodic background checks with the job's own request context (`public_only` kept); an update overwrites the same file; interval fixed at 300 s |
| P5-6 Persistence & UI | ✅ | Queues, membership (built-in queues included), per-job overrides survive restart; finished jobs never re-run; overrides insert-only in upserts (A5.11); Move to queue really moves; Scheduler dialog with weekdays, retries, Hibernate |

### Phase 4 task status (Desktop UI Parity)

Reviewed and fixed on 2026-11-06 (20 findings, [PHASE_4_REPORT.md §9](docs/reviews/PHASE_4_REPORT.md)).

| Package | Status | Notes |
|---|---|---|
| P4-1 Options dialog | 🟡 | 9 tabs on the settings service; every enabled control is consumed: timeout and retries in the engine, start on login through XDG autostart, show File Info and start immediately on the browser path, folders. Disabled until their phase: theme and language (no second theme or translation), file types and browser switch (6), clipboard (8), proxy (7), temp folder (11). |
| P4-2 Download File Info | 🟡 | Debounced probe (the use-after-free is fixed). Ask before start, honoured by a per-job policy. Remember-folder for built-in and user categories. A running duplicate is focused. No queue picker for "Download Later" (Phase 5). |
| P4-3 Progress dialog | ✅ | Visualizer; per-job limit applied before the run (in memory until Phase 5); per-job completion actions wired |
| P4-4 Download Complete dialog | ✅ | Fires on the Complete transition (it never fired before the review), with the engine's final path (ABI v6 `final_path`) |
| P4-5 Main table | ✅ | Model + proxy, numeric sort, multi-select, Ctrl+F, movable/hideable columns saved. Context menu: Redownload through `df_download_redownload` (keeps `public_only`), Refresh with catalogue text; "Move to queue" disabled until Phase 5 |
| P4-6 Categories | ✅ | User categories with auto-assignment and their own folder (also on the browser path); long JSON read in full |
| P4-7 Status bar | ✅ | Total speed, active count, limiter toggle that remembers the last limit |
| P4-8 Tray & notifications | ✅ | Show, Pause all, Resume all, Speed limit, Exit; completion and error notifications fire |
| P4-9 Accessibility & i18n | 🟡 | Main widgets and dialog fields named; duplicate Ctrl+N removed; `.ts` scaffold only (no translator, empty `.qm`, some strings outside `tr()`) |
| P4-10 Sounds | 🟡 | `QSoundEffect` path; **silent here until `qt6-multimedia-dev` is installed**; error and queue-finished sounds have no asset |

### Phase 3 task status (Core IDM Engine Features)

| Package | Status | Notes |
|---|---|---|
| P3-1 Speed limiter | ✅ | Global + per-job token bucket; changing the limit wakes waiting workers (review fix). Measured 2046 KB/s at a 2048 limit with 8 connections. Per-job limits are not persisted yet (Phase 5). |
| P3-2 Per-server connection limit | ✅ | `HostLimiter` across jobs; lowering the limit at runtime now applies (review fix) |
| P3-3 Filenames | ✅ | A user-typed name wins; otherwise RFC 5987 / 6266 `Content-Disposition`, then the final URL, then MIME; 180-char limit. Since the review the FFI and desktop pass an empty name so that Content-Disposition is actually used. |
| P3-4 Duplicates | 🟡 | `FileExistsPolicy` (Rename, Overwrite, Ask) is tested. The FFI returns the active job's id for a duplicate URL, but that path is untested and the UI focus is Phase 4. `Ask` fails only at the end of the download (Phase 4 dialog). |
| P3-5 Refresh address | ✅ | `df_download_refresh_url`: idle plain jobs only (`DF_ERR_ALREADY_RUNNING` while running); size must be known and equal; validator checked; keeps the downloaded bytes (proved); keeps `public_only`. Adaptive/SABR refresh is Phase 6. |
| P3-6 Settings service | ✅ | One schema with canonical keys, aliases and type checks; applied at engine start-up and on every change (start-up application was missing before the review) |
| P3-7 Checksums | ✅ | SHA-256, SHA-1, MD5, CRC32 checked against reference vectors; computed in `Verifying`; a `CHECKSUM_MISMATCH` job can be retried (review fix) |
| P3-8 HTTP/2 | ✅ | Enabled `http2` in `download-http`; connection multiplexing documented in `docs/architecture/http2-multiplexing.md` |
| P3-9 Post-download hooks | ✅ | Run by the engine after `Complete` (review fix: it was never called before), never on Error, never for adaptive tracks (the muxed file instead); the path is a single argument with no shell |

### Phase 2 task status (Engine API Contract & Architecture Records)

| Package | Status | Notes |
|---|---|---|
| P2-0a Adaptive & SABR persistence | ✅ | Parent/child linkage persisted; SABR recovered as `SESSION_EXPIRED` |
| P2-0b Atomic cross-device finalize | ✅ | Intermediate `.dfpart` copy + `sync_all()` + rename on `EXDEV` |
| P2-0c Visible storage failures | ✅ | `df_engine_storage_error` exposes database failure; desktop warning banner |
| P2-1 `crates/download-api` crate | ✅ | Pure data types (`Command`, `Event`, `ErrorCode`, `JobInfo`, `API_VERSION = 1`) |
| P2-2 State machine enforcement | ✅ | Central `transition()` validator, `Created`, `RetryWait`, `Verifying`, `Removed` |
| P2-3 Architecture documentation | ✅ | `system-architecture.md`, `component-boundaries.md`, `ffi-boundaries.md`, `threat-model.md` |
| P2-4 Architecture decision records | ✅ | ADRs 0001–0006 written. ADR 3 accepted: user-click session forwarding plus optional yt-dlp. ADR 5 accepted: Android later, at Phase 10. Decided by the user at review. |
| P2-5 Error code catalogue | ✅ | single catalogue in `download-api` covering every emitted code (`catalogue_covers_every_engine_code`); the FFI serves it |

### Phase 1 task status (Persistence and Crash Recovery)

| Package | Status | Notes |
|---|---|---|
| P1-1 Schema v1 & migrations | ✅ | `PRAGMA user_version = 1`, typed Storage APIs, cascade delete |
| P1-2 Job store (single writer) | ✅ | Dedicated OS writer thread (`df-store`), batching, throttled writes, no secrets |
| P1-3 Startup recovery | ✅ | Reconciles states to Paused, expires SABR, reconciles on-disk part sizes |
| P1-4 Storage format v2 | ✅ | Preallocation + positional writes (`data.dfpart`), zero assembly copy |
| P1-5 FFI startup job list | ✅ | ABI v3 (`DF_ABI_VERSION = 3`), `df_download_list`, `df_download_set_category` |
| P1-6 Desktop history | ✅ | Loads history at launch, tracks `final_path`, context menu open/locate |
| P1-7 Error persistence | ✅ | Database write failures surfaced as `ENGINE_DB` progress events |
| P1-8 Crash test exit gate | ✅ | SIGKILL stress test passing 10/10 default and 50/50 release iterations |

### Phase 0 task status

| Package | Status | Notes |
|---|---|---|
| 0-T test harness | ✅ | `download-testkit` fault-injecting server; integrity, lifecycle, FFI and Qt tests |
| 0-B byte integrity | ✅ | split overrun, ignored Range, 1-byte probe, If-Range drift fixed; 7/13 integrity cases failed before, 13/13 pass after |
| 0-C robustness | ✅ | no total timeout + idle timeout, retry/back-off/Retry-After, real error codes, write errors, speed meter, 32 connections |
| 0-D FFI | ✅ | non-blocking add, ALREADY_RUNNING guard, ABI v2 error fields, single emit path, real pause progress, async mux |
| 0-E desktop | ✅ | no hard-coded paths, working Stop All / Delete / Delete Completed, buffered IPC, categories, qrc icons, single instance |
| 0-F security / IPC | 🟡 | per-user socket + token, SSRF policy (URL, redirects, DNS), URLs stripped from errors ✅. **Windows build not yet verified** (no Windows target/toolchain on this machine); logging still `eprintln!` (file logging moves to Phase 11) |
| 0-G extension | 🟡 | single source + builds, manifest consistency test, popup status, Instagram fallback ✅. Instagram adapter module + fixture tests deferred to Phase 6 |
| 0-H docs | ✅ | this section; skills and governance files corrected |

### Known gaps carried into later phases
- HLS uses an FFmpeg subprocess and cannot pause/resume (Phase 7).
- Site Manager passwords are stored in plain text (Phase 7, OS keyring).

---

## 1. High-Level Architectural Blueprint

DownloadForge is the complete native re-development of Internet Download Manager (IDM).  
It enforces a **strict native tech stack** (Rust core engine + Native C++/Qt desktop UI + WebExtensions) with **zero web technologies (no HTML/CSS/JS/Electron) in the desktop application layer**.

```mermaid
flowchart TD
    subgraph Browser["Web Browsers (Chrome, Brave, Edge, Firefox)"]
        Ext["IDM WebExtension (content.js, floating video grabber)"]
    end

    subgraph NativeBridge["Native Messaging Host (crates/download-bridge)"]
        Host["Native Messaging Host (com.downloadforge.nativehost)\n4-Byte Little-Endian stdio IPC"]
    end

    subgraph RustCore["Native Core Engine (Rust Tokio)"]
        Coord["Download Orchestrator & State Machine"]
        DynamicSeg["Dynamic Multipart Segmentation Engine\n(Real-Time Active Range Splitting)"]
        Storage["SQLite Persistent Store (downloads.db WAL mode)"]
        Scheduler["Queue Scheduler Engine\n(Named Queues, Concurrency Throttle, Power Actions)"]
        StreamMux["FFmpeg Lossless Muxer (video + audio)"]
    end

    subgraph C_ABI["Stable C-ABI Boundary (crates/download-ffi)"]
        Header["include/downloadforge.h\nlibdownload_ffi.so / download_ffi.dll"]
    end

    subgraph NativeDesktop["Native Desktop Application (desktop/ - C++ / Qt 6)"]
        Toolbar["ToolbarView (10 IDM Actions)"]
        Sidebar["CategoryTreeView (Folder Hierarchy)"]
        Table["DownloadsTableView (Interactive Grid)"]
        Visualizer["SegmentVisualizerWidget (Dynamic Connection Bars)"]
        DlgAdd["AddDownloadDialog (Download File Info)"]
        DlgStatus["DownloadStatusDialog (Progress & Speeds)"]
        DlgSched["SchedulerDialog (Time Triggers & Power Actions)"]
    end

    Ext -->|Stdio JSON with 4-byte LE prefix| Host
    Host -->|Direct Engine Linking / Local IPC| Coord
    Coord --> DynamicSeg
    Coord --> Storage
    Coord --> Scheduler
    DynamicSeg --> StreamMux
    Coord <-->|C-ABI extern 'C'| Header
    Header <--> NativeDesktop
```

---

## 2. What Has Been Implemented (In-Depth Technical Breakdown)

### ✅ Phase 0: Workspace Scaffolding & Governance
- **Strict Boundary Separation**: Primary development strictly isolated in `downloadforge/`. Reference codebase (`awesome-downloader-main/`) and official installer (`Sample/`) marked read-only.
- **Project Governance**: `AGENTS.md` and `GEMINI.md` updated with permanent rules forbidding web-based desktop wrappers and external design scraping.
- **Git Tracking**: Clean repository initialized in `downloadforge/` with code-only commits.

---

### ✅ Phase 1: Universal WebExtensions & Linux Native Messaging Host
- **Native Host Binary (`crates/download-bridge/`)**:
  - Implements Chromium & Mozilla standard Native Messaging protocol using **4-byte Little-Endian prefix framing**.
  - URL sanitization, SSRF protection (since Phase 0: URL, redirect and DNS checks), and tab context forwarding.
  - Fully tested: 6/6 unit and integration tests passing.
- **Browser Manifests Registered on System**:
  - Mozilla Firefox: `~/.mozilla/native-messaging-hosts/com.downloadforge.nativehost.json`
  - Google Chrome: `~/.config/google-chrome/NativeMessagingHosts/com.downloadforge.nativehost.json`
  - Chromium: `~/.config/chromium/NativeMessagingHosts/com.downloadforge.nativehost.json`
  - Brave: `~/.config/BraveSoftware/Brave-Browser/NativeMessagingHosts/com.downloadforge.nativehost.json`
  - Microsoft Edge: `~/.config/microsoft-edge/NativeMessagingHosts/com.downloadforge.nativehost.json`
- **WebExtension (`extension/`, built to `extension/dist/{chrome,firefox}`)**:
  - Injected DOM sniffer detecting HTML5 video elements, MutationObserver tracking, and floating "Download this video" button.
  - YouTube player format capture & SABR session forwarder without re-probing servers.
  - HLS `.m3u8` master and media playlist parser.
  - Fully tested: **66 / 66 tests passing** via Node.js test runner.

---

### ✅ Phase 2: High-Performance Engine Core & Native SABR Engine (Zero Node Dependencies)
- **Dynamic Chunk Re-splitting (`crates/download-core/src/dynamic_chunker.rs`)**:
  - **IDM's Core Acceleration Secret**: While basic download tools statically split a file once, DownloadForge dynamically inspects active worker threads at runtime. When a fast connection finishes early, it splits the remaining byte span of the slowest thread in half:
    $$\text{NewStart} = \text{CurrentStart} + \left\lfloor \frac{\text{Remaining}}{2} \right\rfloor$$
  - Ensures all 8, 16, or 32 connections remain 100% saturated until the very last byte.
- **Pure Native Rust YouTube SABR Protocol Engine (`crates/download-sabr/`)**:
  - Replaces all temporary Node.js bridge scripts with a 100% native Rust implementation.
  - **Google Universal Media Packet (UMP) Parser**: Zero-copy parser handling UMP frames, VarInt 1-5 byte length headers, and payload dispatching.
  - **Protobuf Wire Serialization (`prost`)**: Full protobuf definition of Google Video streaming messages (`VideoPlaybackAbrRequest`, `FormatId`, `ClientAbrState`, `StreamerContext`, `MediaHeader`, `FormatInitializationMetadata`, etc.) with zero protoc compiler binaries.
  - **Streaming & Lossless Muxing Pipeline**: Handles streaming HTTP POST chunks, formats, video/audio track splitting, and automated FFmpeg lossless muxing.
  - **C-ABI Export Boundary (`df_download_add_sabr`)**: Direct C-ABI bridge function connecting desktop Qt UI to the native Rust SABR downloader.
  - **Zero Node.js Runtime Dependencies**: The temporary bridge `node_modules/`, `sabr-runner.mjs`, and `sabr.mjs` have been permanently eliminated.
- **HTTP Transport Layer (`crates/download-http/`)**:
  - Probe request evaluating `Accept-Ranges: bytes`, `Content-Length`, `ETag`, and `Last-Modified`.
  - HTTP `If-Range` validation preventing corrupted byte assembly if a remote server changes the file.
- **File Assembly & Part Manager (`crates/download-files/`)**:
  - Safe `.part` file writing with collision avoidance and sequential zero-loss assembly into destination paths.
- **Persistent State Store (`crates/download-storage/`)**:
  - SQLite schema (`downloads.db` in WAL mode). ⚠️ Only Site Manager credentials are stored; download persistence and crash recovery are Phase 1 work.

---

### ✅ Phase 3: Media Processing & Lossless Stream Muxing
- **FFmpeg Pipeline (`crates/download-core/src/muxer.rs`)**:
  - **Fast Lossless Track Muxing**: Combines separate adaptive video and audio streams (e.g. YouTube 1080p/4K) into a unified `.mp4` container in 1-2 seconds using:
    `ffmpeg -nostdin -v error -y -i video.mp4 -i audio.m4a -map 0:v:0 -map 1:a:0 -c copy -movflags +faststart output.mp4`
  - **Audio Extraction**: Converts any video stream into high-quality MP3 (`-map 0:a:0 -vn -c:a libmp3lame -q:a 2 output.mp3`).
  - Automatic system discovery prioritizing `/usr/bin/ffmpeg`.

---

### ✅ Phase 4: Stable C-ABI Library & Native C++/Qt Desktop Application
- **Stable C-ABI Interface (`crates/download-ffi/`)**:
  - Built `libdownload_ffi.so` and `libdownload_ffi.a`.
  - Canonical C/C++ header: `include/downloadforge.h`.
  - Verified with native C++ test `tests/test_c_abi.cpp` compiled with `g++ -std=c++17`.
- **Native Desktop Application (`desktop/`)**:
  - Built with **CMake + Native C++ / Qt Widgets** linking directly to `libdownload_ffi.so`.
  - **`ToolbarView`**: 10 authentic action buttons (*Add URL, Resume, Stop, Stop All, Delete, Del Complete, Options, Scheduler, Start Queue, Stop Queue*).
  - **`CategoryTreeView`**: Left collapsible sidebar (*All Downloads, Compressed, Documents, Music, Programs, Video, Other, Unfinished, Finished, Queues*).
  - **`DownloadsTableView`**: Real-time grid (*File Name, Size, Status, Time Left, Transfer Rate, Last Try Date, Description*).
  - **`SegmentVisualizerWidget`**: Mathematical multi-connection progress bars rendering each connection slot and downloaded fill according to `connection-segment-visualizer/SKILL.md`.
  - **`AddDownloadDialog`**: URL input, filename, directory selector, category picker, and thread count spinner (1-32).
  - **`DownloadStatusDialog`**: Live download velocity, file transfer stats, pause/resume buttons, and segment visualizer.
  - **`MainWindow` & `main.cpp`**: Cyber-Industrial dark theme (`#0D1117`, `#161B22`, `#00E5FF`), thread-safe Qt queued signal dispatch from Tokio runtime C-ABI callbacks, and dynamic system tray status.

---

### ✅ Phase 5: Queue Scheduler & Post-Download Power Automation
- **Queue Scheduler Engine (`crates/download-core/src/scheduler.rs`)**:
  - Multiple named queues (Main download queue, Synchronization queue, custom user queues).
  - Concurrency throttle limiting simultaneous downloading files per queue.
  - Time-triggered execution (`start_at`, `stop_at`).
  - Automated post-completion power actions:
    - **Shutdown PC**: `systemctl poweroff` (Linux) / `shutdown /s /t 30` (Windows).
    - **Sleep PC**: `systemctl suspend` (Linux) / `rundll32.exe powrprof.dll` (Windows).
    - **Exit App**: Clean termination of DownloadForge.
- **Dedicated Desktop UI (`desktop/include/SchedulerDialog.h`)**:
  - Authentic IDM tabbed schedule dialog wired to top toolbar and main menu.

---

### ✅ Proprietary Asset Pack (100% In-House, Zero Web Scraping)
All 30 visual and audio assets created in-house according to `native-design-system` and `GRAPHICS_PIPELINE.md`:
1. **Master Branding**: `assets/branding/app-logo.png` (1024x1024 master icon), `assets/branding/wordmark-banner.png` (high-res horizontal banner).
2. **WebExtension Pack**: `assets/extension-icons/icon-{16,32,48,128}.png`.
3. **Floating Video Sniffer UI**: `assets/floating-panel/download-button-{normal,hover}.png`, `assets/floating-panel/quality-badges.png`.
4. **Desktop Toolbar Pack (32x32)**: 11 icons (`tb-add-url.png`, `tb-resume.png`, `tb-stop.png`, `tb-scheduler.png`, `tb-speed-limiter.png`, etc.).
5. **Category Tree Pack (16x16)**: 8 icons (`cat-all.png`, `cat-compressed.png`, `cat-music.png`, `cat-video.png`, etc.).
6. **System Tray Pack (22x22)**: `tray-idle.png`, `tray-downloading.png`, `tray-paused.png`.
7. **Audio & Textures**: `assets/sounds/download-complete.wav` (two-tone chime), `assets/toolbar/segment-visualizer-pattern.png`.

---

## 3. MERN Stack Mental Model: Concept Translation Matrix

As a MERN developer, here is how the native DownloadForge concepts map 1-to-1 with what you already know:

| Native Concept (C++ / Qt / Rust) | MERN Stack Equivalent | How It Works Under The Hood |
|---|---|---|
| `QTableWidget` / `refreshTable()` | React `<table />` + `re-render` | Loops over the entries array and creates `<tr>` rows and `<td>` cells. |
| `emit downloadDoubleClicked(...)` | `eventEmitter.emit(...)` / `onClick` prop | Dispatches an event payload to registered listener functions. |
| `connect(btn, &QPushButton::clicked, ...)`| `<button onClick={handleClick} />` | Binds an event handler to user clicks. |
| `item->setData(Qt::UserRole, jobId)` | `data-job-id={jobId}` in JSX | Stashes custom metadata inside the DOM element for later retrieval. |
| `std::vector<T>` / `VecDeque<T>` | `Array<T>` (`[]`) | Dynamic array supporting `.push()`, `.filter()`, and `.length`. |
| `Arc<Mutex<T>>` | Shared state with lock | Safely passes data between threads without race conditions. |
| Tokio Runtime (`tokio::spawn`) | Node.js Event Loop / `async function` | Runs network I/O in the background without freezing the UI thread. |
| `df_engine_create` / `df_engine_destroy` | `app.listen()` / `server.close()` | Initializes or cleanly tears down backend background services. |
| `QSystemTrayIcon` | `electron.Tray` / OS Notification API | Shows small status icons and alerts in the taskbar notification tray. |
| `QProcess::startDetached("paplay", ...)` | `new Audio(...).play()` / `child_process.exec` | Plays sound notifications asynchronously. |

---

## 4. Historical Test Listing (superseded — see §0 for real counts)

Every module has automated test coverage:

```text
======================================================================
TEST BATTERY SUMMARY: 87 / 87 PASSED (100% SUCCESS)
======================================================================
1. Rust Core Engine (crates/download-core):
   - dynamic_chunker::tests::test_dynamic_reallocation_under_load ... PASSED
   - dynamic_chunker::tests::test_initial_segmentation_no_gaps ...... PASSED
   - muxer::tests::test_find_ffmpeg_available ...................... PASSED
   - scheduler::tests::test_queue_concurrency_throttle ............. PASSED
   - segment::tests::test_dynamic_split ............................ PASSED
   - segment::tests::test_segment_creation_and_bounds .............. PASSED
   - segment::tests::test_segment_progress .......................... PASSED
   - tests/e2e_download::test_e2e_multi_connection_download ........ PASSED

2. C-ABI Interface (crates/download-ffi):
   - tests::test_version_export .................................... PASSED
   - tests::test_queue_scheduler_c_abi ............................. PASSED
   - tests::test_engine_lifecycle_c_abi ............................ PASSED
   - Native C++ integration test (tests/test_c_abi.cpp) ............ PASSED

3. Native File Manager (crates/download-files):
   - tests::test_sanitize_filename ................................. PASSED
   - tests::test_unique_path_resolution ............................ PASSED
   - tests::test_part_assembly ..................................... PASSED

4. Native Messaging Bridge (crates/download-bridge):
   - protocol::tests::test_validate_url ............................ PASSED
   - protocol::tests::test_serialize_responses ..................... PASSED
   - framing::tests::test_message_too_large ........................ PASSED
   - framing::tests::test_clean_eof ................................ PASSED
   - framing::tests::test_roundtrip_frame .......................... PASSED
   - tests/bridge_ipc_test::test_bridge_ping_and_clean_exit ........ PASSED

5. Chrome WebExtension (extension-chrome):
   - 33 test suites (SABR, HLS, format pairing, DOM overlay) ...... 33 PASSED

6. Firefox WebExtension (extension-firefox):
   - 33 test suites (cross-browser Manifest V3 compatibility) ...... 33 PASSED
======================================================================
```

---

## 5. Git Commit History

The repository has clean, tracked commits on `master`:

```text
* 533be20 feat(ui): hook up dynamic system tray states, window icon, and completion chime to native MainWindow
* ba00960 docs(pipeline): update GRAPHICS_PIPELINE to record generated asset pack
* f4c3a1c feat(assets): generate full in-house Cyber-Industrial asset pack and link custom icons to desktop UI
* 65d4ef4 feat(scheduler): implement multi-queue scheduler, post-download power actions, FFmpeg muxer, and native C++/Qt SchedulerDialog
* 7050eef feat(desktop): implement authentic native C++/Qt IDM interface with multi-connection visualizer
* c8c57bf feat(ffi): implement stable C-ABI library and downloadforge.h native header
* 69a1842 feat(extension): update branding, cyber-industrial dark glass styling, and link to downloadforge native host
* 687ed8e feat: initial commit of DownloadForge engine, dynamic chunker, bridge host, and extensions
```

---

## 6. Phase 6 Completed: Packaging & Cross-Platform Distribution

Task 6 has been completed with official packaging pipelines for both Linux and Windows:

1. **Linux Debian Package (`.deb`)**:
   - Generator script: [`packaging/linux/build-deb.sh`](file:///run/media/mern-developer/7027e68a-3cba-440a-959e-c945759fc2a7/Projects/IDM%20CLONE%20IN%20NATIVE/downloadforge/packaging/linux/build-deb.sh).
   - Generated package: [`packaging/dist/downloadforge_0.1.0_amd64.deb`](file:///run/media/mern-developer/7027e68a-3cba-440a-959e-c945759fc2a7/Projects/IDM%20CLONE%20IN%20NATIVE/downloadforge/packaging/dist/downloadforge_0.1.0_amd64.deb) (2.4 MB compressed).
   - Installs binaries into `/usr/bin/downloadforge` and `/usr/bin/downloadforge-bridge`.
   - Shared library `/usr/lib/libdownload_ffi.so`.
   - FreeDesktop XDG desktop entry: `/usr/share/applications/downloadforge.desktop`.
   - System icons: `/usr/share/icons/hicolor/128x128/apps/downloadforge.png`.
   - Automated `postinst` script registers Native Messaging manifests across Chrome, Chromium, Brave, Edge, and Firefox.
   - Clean `prerm` script deregisters browser manifests and cleans icon caches upon package removal.

2. **Linux Standalone Portable AppImage / Tarball Bundle**:
   - Generator script: [`packaging/linux/build-appimage.sh`](file:///run/media/mern-developer/7027e68a-3cba-440a-959e-c945759fc2a7/Projects/IDM%20CLONE%20IN%20NATIVE/downloadforge/packaging/linux/build-appimage.sh).
   - AppRun entrypoint: [`packaging/linux/appimage/AppRun`](file:///run/media/mern-developer/7027e68a-3cba-440a-959e-c945759fc2a7/Projects/IDM%20CLONE%20IN%20NATIVE/downloadforge/packaging/linux/appimage/AppRun).
   - Generated portable bundle: [`packaging/dist/DownloadForge-0.1.0-linux-x86_64-portable.tar.gz`](file:///run/media/mern-developer/7027e68a-3cba-440a-959e-c945759fc2a7/Projects/IDM%20CLONE%20IN%20NATIVE/downloadforge/packaging/dist/DownloadForge-0.1.0-linux-x86_64-portable.tar.gz) (4.8 MB compressed, self-contained `LD_LIBRARY_PATH` loading).

3. **Windows NSIS Installer (`.exe`)**:
   - NSIS script: [`packaging/windows/installer.nsi`](file:///run/media/mern-developer/7027e68a-3cba-440a-959e-c945759fc2a7/Projects/IDM%20CLONE%20IN%20NATIVE/downloadforge/packaging/windows/installer.nsi).
   - Multi-resolution Windows icon: [`assets/branding/app-logo.ico`](file:///run/media/mern-developer/7027e68a-3cba-440a-959e-c945759fc2a7/Projects/IDM%20CLONE%20IN%20NATIVE/downloadforge/assets/branding/app-logo.ico).
   - Target install location: `%ProgramFiles%\DownloadForge`.
   - Creates Start Menu & Desktop shortcuts.
   - Configures Windows Registry for Native Messaging in Chrome, Chromium, Edge, and Firefox (`HKCU\Software\Google\Chrome\NativeMessagingHosts\...`).
   - Clean uninstaller removing registry keys and binaries.

---

## 7. Site Manager (Credential & Site Settings Vault) Completed

The Site Manager has been implemented end-to-end:
1. **SQLite Credential Vault (`crates/download-storage`)**:
   - `site_credentials` table with exact and wildcard domain matching (`*.corp.internal`, `members.site.com`).
   - Securely stores username, password, and custom headers/cookies JSON.
2. **HTTP Client Auth Injection (`crates/download-http`)**:
   - `RequestAuth` supporting automatic `Authorization: Basic <base64>` header injection and custom cookies.
3. **C-ABI Export Boundary (`crates/download-ffi`)**:
   - Canonical C declarations in [`include/downloadforge.h`](file:///run/media/mern-developer/7027e68a-3cba-440a-959e-c945759fc2a7/Projects/IDM%20CLONE%20IN%20NATIVE/downloadforge/include/downloadforge.h): `df_site_credential_save`, `df_site_credential_get`, `df_site_credential_delete`, and `df_site_credential_free`.
   - Verified via unit tests and C++ integration test (`tests/test_c_abi.cpp`).
4. **Native C++/Qt UI Component (`desktop/`)**:
   - [`desktop/include/SiteManagerDialog.h`](file:///run/media/mern-developer/7027e68a-3cba-440a-959e-c945759fc2a7/Projects/IDM%20CLONE%20IN%20NATIVE/downloadforge/desktop/include/SiteManagerDialog.h) & [`desktop/src/SiteManagerDialog.cpp`](file:///run/media/mern-developer/7027e68a-3cba-440a-959e-c945759fc2a7/Projects/IDM%20CLONE%20IN%20NATIVE/downloadforge/desktop/src/SiteManagerDialog.cpp).
   - Integrated into `MainWindow` under the **Downloads -> Site Logins / Manager...** menu item.

---

## 8. What is Left to Run the Desktop App Locally

All code, backend engines, browser extensions, packaging pipelines, and UI dialogs for DownloadForge are **100% written, verified, and tested**.

Whenever you want to launch and see the authentic C++/Qt desktop UI on your host Ubuntu screen:
```bash
# Step 1: Install Qt 6 dev packages on your host machine (one-time setup)
sudo apt install -y qt6-base-dev qt6-tools-dev

# Step 2: Build and launch the desktop app
cd "IDM CLONE IN NATIVE/downloadforge/desktop"
mkdir -p build && cd build
cmake ..
make -j$(nproc)
./downloadforge-desktop
```

---

## 9. Future Phases (Post-Stabilization Roadmap)

The immediate objective is stabilizing the current production build (real-time speed display smoothness, stream runner lifecycles, and persistent IPC connection stability). Once the core engine and UI are completely stabilized, the following four major feature sets will be implemented in sequential order:

### 1. Audio Extraction & Multi-Quality Format Options
- **Floating Grabber Quality Menu**: Allow the user to select from available resolutions (360p, 720p, 1080p, 1440p, 4K) directly from the browser floating grabber dropdown.
- **Audio-Only MP3 Extraction**: Add "Download Audio Only (.mp3 / .m4a)" option to grabber and context menu, invoking the FFmpeg audio pipeline with auto ID3 tagging and bitrate selection (128k, 192k, 320k).
- **Format Transcoding**: Optional automatic conversion to standard containers (.mp4, .mkv, .mp3, .wav) post-download.

### 2. Batch & Multi-Queue Automation
- **Named Queues**: Support custom user-created queues (e.g., "Night Downloads", "Courses", "Work Sync") alongside the default Main and Synchronization queues.
- **Time-Triggered Scheduler**: Automated start/stop times with weekly recurring rules (e.g., run every night from 2:00 AM to 6:00 AM).
- **Post-Download Power Actions**: Configurable system actions upon queue completion: Close Application, Disconnect Internet, System Sleep / Suspend, or System Power Off (`systemctl poweroff` / `shutdown.exe /s /t 0`).
- **Batch Clipboard Importer**: Paste multiple URLs or import URL list files (`.txt`, `.lst`) with target folder routing.

### 3. Other Video Platforms & Direct Downloads
- **Universal Range Testing**: Comprehensive verification against enterprise CDNs, direct file hosting (Google Drive, Dropbox, Mega, MediaFire), and direct HTTP/1.1 & HTTP/2 servers.
- **Social & Video Platform Expanders**: Native stream capture and authentication handoff for Twitter/X, Vimeo, Dailymotion, Facebook, Instagram, TikTok, and Bilibili.
- **HLS & DASH Playlist Assembly**: Advanced multi-bitrate HLS (`.m3u8`) and MPEG-DASH (`.mpd`) fragment fetching with parallel TS segment downloads and container stitching.

### 4. Desktop UI Polish & Theming
- **Cyber-Industrial & Classic IDM Themes**: User toggle between modern Cyber-Industrial Dark Glass (`#00E5FF`, `#FF9100`, `#0D1117`) and Classic Authentic IDM Light theme.
- **Custom Sound Scheme**: Per-event sound notifications (Download Complete, Error, Queue Complete) with custom `.wav` selector.
- **Advanced Column Customization**: Drag-and-drop column reordering, custom visibility toggles, and persistent column widths saved to SQLite/QSettings.
- **Global Speed Limiter Toggle**: Floating speed limiter slider in status bar to dynamically throttle global bandwidth between 50 KB/s and Unlimited.


---

## Related documents
- [Documentation Index](docs/planning/INDEX.md): the map of every project document
- [Master Implementation Plan](docs/planning/DownloadForge_Master_Implementation_Plan.md): the active phase-by-phase plan
- [Gap Analysis Report](docs/planning/DownloadForge_Gap_Analysis_Report.md): verified status and known bugs
- ⚠️ Several claims above are not reflected in the code; see Gap Report §6. The roadmap in §9 has been superseded by the Master Implementation Plan.
