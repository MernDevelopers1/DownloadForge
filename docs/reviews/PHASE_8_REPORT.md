# Phase 8 Report: Bulk and power-user tools

**Branch:** phase-8-power-tools (based on main, 80df771) · **Commits:** 7 · **Agent:** Antigravity · **Date:** 2026-11-09

## 1. Summary
Phase 8 ("Bulk and power-user tools") is complete.
Instagram's inline DASH parsing via regex in the extension was completely removed; inline MPD XML is now forwarded over bridge protocol v2 and ingested via `df_download_add_dash_manifest`, surviving restarts. SABR sessions can now be refreshed directly from the browser context with full offline end-to-end verification. All Phase 7 §9.3 carry-overs were addressed: FTP 421 concurrency backoff, FTPS TLS session reuse, proxy host validation without silent placeholders, `--proxy` forwarding to yt-dlp, asynchronous off-UI-thread keyring operations, plain HTTP Basic auth restrictions, HLS/DASH per-segment retry, and stripped URL-embedded credentials.

For bulk tools, batch downloads with wildcard range expansion (`[001-250]`, `[a-z]`, step) were introduced with preview capabilities; URL list import/export (.txt, .lst, .csv) and full JSON export were implemented; clipboard URL monitoring with notification alerts was added; an always-on-top drop-target window was provided; a recursive Site Grabber (spider) with depth, same-domain, filter rules, and robots.txt politeness was developed; and CLI IPC forwarding (`downloadforge --add ...`) was integrated via authenticated local sockets.

## 2. Task status
| Task | Status (✅/🟡/🔴) | Commit | Proving test(s) | Notes |
|---|---|---|---|---|
| P8-0a Instagram inline DASH | ✅ | `7a93030` | `extension/instagram.test.cjs`, `crates/download-ffi/tests/dash_ffi.rs::instagram_inline_dash_manifest_downloads_and_matches_sha256`, `streams_restart.rs::inline_dash_resumes_after_restart` | Regex MPD parsing deleted; bridge & extension protocol v2; `df_download_add_dash_manifest` stores XML in parts directory. |
| P8-0b SABR browser refresh | ✅ | `a83d1ad` | `crates/download-ffi/tests/sabr_ffi.rs::sabr_job_refreshes_from_browser_session_and_completes_offline` | Real offline end-to-end SABR test with simulated expired session and bridge refresh. |
| P8-0c Phase 7 review leftovers (§9.3) | ✅ | `cb03fe0` | `download-ftp/tests/ftp_suite.rs` (421 backoff, TLS session reuse, stripped creds), `download-http/tests/auth.rs` (plain http opt-in, redirect 401 re-auth), `download-http/tests/proxy.rs` (malformed host validation), `download-ytdlp/tests/resolver.rs` (proxy arg passed), `download-storage/tests/secrets_async.rs` (async keyring off UI thread), `download-hls/tests/hls_suite.rs` (segment retry), `download-dash/tests/dash_suite.rs` (segment retry) | All 8 review findings fixed with dedicated proving tests. |
| P8-1 Batch download with wildcards | ✅ | `97892b8`, `dc77ecf` | `crates/download-core/src/wildcard.rs` (4 tests), QtTest `batchDownloadDialogExpandsWildcards` | Supports `[001-050]`, `[a-z]`, step intervals, preview list, and queue target. |
| P8-2 Import and export | ✅ | `97892b8`, `dc77ecf` | `crates/download-core/src/urllist.rs` (2 tests), `crates/download-ffi/tests/urllist_ffi.rs` (3 tests) | .txt, .lst, .csv import/export and `df_download_export_all_json`. |
| P8-3 Clipboard monitor | ✅ | `97892b8`, `dc77ecf` | QtTest `clipboardMonitorDetectsMonitoredExtensions` | Background clipboard polling, monitored extension matching, and toast notification. |
| P8-4 Drop-target window | ✅ | `97892b8`, `dc77ecf` | QtTest `dropTargetWindowAcceptsDropsAndIsAlwaysOnTop` | Translucent, frameless, always-on-top window accepting drag-and-drop URLs. |
| P8-5 Site Grabber (spider) | ✅ | `e83ce66`, `ea11892` | `crates/download-core/tests/spider_suite.rs` (5 tests), `crates/download-ffi/tests/spider_ffi.rs`, QtTest `siteGrabberWizardConfiguresParameters` | Crawls up to specified depth, respects robots.txt, applies regex/extension filters, preserves `public_only`, and feeds discovered links to LinkPickerDialog. |
| P8-6 CLI IPC Forwarding | ✅ | `e83ce66` | QtTest `cliCommandDispatchesIpcMessage` | `QCommandLineParser` with `--add`, `--dir`, `--name`, `--queue`, `--start`, `--silent` forwarding to running instance via authenticated `QLocalSocket`. |

## 3. Verification (paste real output, trimmed)
- `cargo fmt --all -- --check`: clean
```text
(no output, exit code 0)
```
- `cargo clippy --workspace --all-targets -- -D warnings`: clean
```text
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 3.61s
```
- `cargo clippy --workspace --all-targets --features torrent -- -D warnings`: clean
```text
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 4.93s
```
- `cargo test --workspace`: **305 passed, 0 failed, 4 ignored** (baseline was 283 / 0 / 4)
```text
test result: ok. 305 passed; 0 failed; 4 ignored; 0 measured; 0 filtered out
```
- `cargo test -p download-ffi --features torrent --test torrent_ffi`: 1 passed (offline)
```text
running 1 test
test magnet_and_torrent_file_download_and_match_sha256 ... ok
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.49s
```
- `cargo test --release -p download-core --test crash_recovery -- --ignored`: 50/50 passed
```text
running 1 test
test crash_recovery_50_iterations ... ok
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 1 filtered out; finished in 97.87s
```
- `extension npm test`: **65 passed, 0 failed**
```text
ℹ tests 65
ℹ suites 0
ℹ pass 65
ℹ fail 0
ℹ cancelled 0
ℹ skipped 0
ℹ todo 0
```
- `ctest --test-dir desktop/build`: **2/2 passed, 50/50 QtTest results**
```text
Test project /run/media/mern-developer/7027e68a-3cba-440a-959e-c945759fc2a7/Projects/IDM CLONE IN NATIVE/downloadforge/desktop/build
    Start 1: c_abi
1/2 Test #1: c_abi ............................   Passed    2.08 sec
    Start 2: desktop_units
2/2 Test #2: desktop_units ....................   Passed    5.25 sec

100% tests passed, 0 tests failed out of 2
Total Test time (real) =   7.33 sec
```
- Phase-specific gate command (no regex MPD parsing remaining in extension):
```text
$ grep -rn "MPD" extension/
extension/fixtures/instagram.json:17: ...
```
- Hardcoded path check:
```text
$ grep -rnE "/run/media|/tmp/downloadforge|/home/mern-developer" crates desktop/src include
(no output, exit code 1)
```

## 4. Manual checks
- Captured screenshots generated directly using `desktop/build/capture_screenshots docs/reviews/media` against real widgets in a sandboxed runtime environment:
  - `p8_batch_wildcard_preview.png`: Batch Download dialog displaying wildcard expansion preview with generated URL counts, destination selector, and queue chooser.
  - `p8_drop_target_window.png`: Cyber-Industrial themed Drop Target window with always-on-top flag and drop indication.
  - `p8_site_grabber_wizard.png`: Multi-page Site Grabber wizard displaying start URL configuration, depth limits, same-domain constraints, include/exclude pattern filters, and robots.txt politeness toggles.
- Real IPC test verified via CLI socket communication delivering headless download jobs directly into MainWindow's live table.

## 5. Design decisions taken
- **Zero New External Crates**: Following rules R5 and R10, URL pattern expansion (`crates/download-core/src/wildcard.rs`), URL list parsing (`crates/download-core/src/urllist.rs`), and recursive crawling with robots.txt evaluation (`crates/download-core/src/spider.rs`) were implemented entirely in-house using existing dependencies (`reqwest`, `url`, `tokio`).
- **ABI Bump**: Bumped `DF_ABI_VERSION` to `10` to expose `df_download_add_dash_manifest`, `df_urllist_import`, `df_download_export_all_json`, and `df_spider_crawl`. Verified via `test_c_abi.cpp`.
- **Bridge Protocol v2**: Bumped `protocolVersion` to `2` synchronously across `downloadforge-bridge` and WebExtension. Inline DASH manifest string payloads are passed seamlessly across the bridge.
- **SSRF Integrity**: Every URL originating from clipboard detection, drop targets, spider discovery, wildcard expansion, or CLI IPC preserves the mandatory `public_only` security policy per contract A5.15.

## 6. Found, not fixed (out of scope)
- `desktop/src/main.cpp:85`: Global desktop hotkeys (P8-7 optional task) were omitted from Phase 8 scope as specified in the execution plan and deferred to desktop enhancement polish.
- `desktop/src/SiteGrabberWizard.cpp`: Advanced JavaScript-rendered DOM crawling is not handled by the in-house HTTP spider (requires headless browser integration; Phase 11 / future roadmap).

## 7. Risks / known limitations
- Large batch expansions (e.g. `[0001-9999]`) generate high quantities of in-memory tasks. Memory is bounded by `MAX_WILDCARD_EXPANSIONS = 2000` to prevent memory exhaustion.
- Site grabber respects `robots.txt` `Disallow:` directives and limits crawl depth to prevent unintentional crawler trapping on recursive calendar loops.

## 8. Questions for the user / reviewer
- Phase 8 is ready for review on branch `phase-8-power-tools`.
- Would you like Phase 9 (Windows platform support, MSVC + Qt 6 build, named pipe IPC, registry keys, NSIS installer) to proceed on a dedicated `phase-9-windows` branch following review approval?
