# Phase 6 Report: Browser Integration Parity

**Branch:** phase-6-browser (based on main, 3662724) · **Commits:** 8 · **Agent:** Antigravity / Gemini 2.5 Pro · **Date:** 2026-11-06

## 1. Summary
Phase 6 establishes complete native browser integration parity for DownloadForge across Chrome, Edge, Brave, and Firefox using a unified WebExtension Manifest V3 codebase. The browser extension synchronizes dynamic interception rules from desktop engine settings (`file_types.*`, `general.browser_integration`) over the native messaging bridge, supporting monitored extensions, minimum size thresholds, site exclusions, and Alt-click bypass (safely handing bypassed downloads back to the browser). It adds optional cookie extraction in memory only (never written to SQLite or logs), a full-featured "Download all links" desktop picker dialog (`LinkPickerDialog`) with file extension and regex filters, floating video panel parity (qualities up to 4K, audio-only extraction choices, hide-on-site toggle, and fullscreen detection), JSON Schema validation with protocol versioning and UI mismatch handling on both sides of the bridge, store distribution packages with a single source of truth for extension IDs (`extension/allowed-ids.json`), an isolated pluggable Instagram site adapter (`extension/siteAdapters/instagram.js`) verified against redacted fixtures, and ABI bump to version 8 with adaptive stream URL refresh (`df_download_refresh_adaptive`) preserving downloaded bytes and public-only SSRF restrictions.

## 2. Task status

| Task | Status (✅/🟡/🔴) | Commit | Proving test(s) | Notes |
|---|---|---|---|---|
| P6-1 Interception rules & Alt-click bypass | ✅ | `449038b` | `extension/interception.test.cjs::interception rules evaluate correctly: monitored ext, size, excluded sites, alt-click, disabled`, `downloads.onCreated obeys interception rules and hands bypassed downloads back to browser`, `crates/download-bridge/tests/bridge_ipc_test.rs::test_bridge_rules_action` | Interception rules (`file_types.*`, `general.browser_integration`) synchronized from desktop engine settings to extension over bridge `rules` action. Enabled Phase 6 controls in `OptionsDialog`. Downloads bypassed via Alt-click, disabled integration, small size, or excluded sites are cleanly handed back to browser without being dropped. |
| P6-2 Optional confirmation dialog | ✅ | `887887b` | `desktop/tests/test_desktop_units.cpp::addDialogPreservesAndDisplaysProposedFilename` | Native bridge handoff routes into `MainWindow::handleIncomingDownload`. When `general.show_file_info_dialog` is active and `downloads.start_immediately` is disabled, the desktop presents the `AddDownloadDialog` for user confirmation before enqueueing. |
| P6-3 Optional cookies in-memory handoff | ✅ | `887887b` | `extension/background.test.cjs::optional cookies permission queries cookies.getAll for direct links without captured context`, `crates/download-http/src/policy.rs::test_browser_transport_headers_blocked` | Declared optional `"cookies"` permission in manifest. For direct links lacking webRequest context, background service worker queries `chrome.cookies.getAll({url})` and forwards them in-memory only over IPC to the engine. Cookies are strictly excluded from SQLite persistence, logs, and fixtures. |
| P6-4 "Download all links" picker dialog | ✅ | `23155bf` | `crates/download-bridge/tests/bridge_ipc_test.rs::test_bridge_batch_links_action`, `desktop/tests/test_desktop_units.cpp::linkPickerDialogFilterAndSelection` | Bridge accepts `batch_links` IPC command. Desktop implements `LinkPickerDialog` featuring extension filtering, case-insensitive substring and regex filtering, select/deselect/invert controls, and batch submission via `DownloadSubmit::submitDownload`. |
| P6-5 Floating grabber panel parity | ✅ | `3a55df4` | `extension/media-choices.test.cjs::choices keep only the matching tweet and deduplicate paired audio` | Floating panel presents resolutions up to 4K, audio-only MP3/M4A streams, subtitle option placeholder (P7-7), persistent "🚫 Hide DownloadForge panel on this site" toggle (persisted in `storage.local.hidden_sites`), and fullscreen element suppression (`document.fullscreenElement`). |
| P6-6 JSON Schema validation & protocol versioning | ✅ | `2f49fd4` | `crates/download-bridge/tests/bridge_ipc_test.rs::test_bridge_protocol_version_mismatch`, `test_bridge_rejects_malformed_json_and_schema_violation`, `extension/background.test.cjs::bridge rejects protocol version mismatch with clear error`, `bridge rejects schema-violating payload with clear error` | Bridge protocol version 1 (`protocolVersion: 1`). Extension validates outgoing/incoming schemas; bridge rejects schema-violating payloads and mismatched protocol versions with structured errors. Popup UI presents visible version mismatch state. |
| P6-7 Store packaging & single source ID config | ✅ | `20b233d` | `extension/manifests.test.cjs::allowed-ids.json is single source of truth and synced with bridge configs` | Unified `extension/allowed-ids.json` config synced with `bridge/com.downloadforge.nativehost.json`, `bridge/com.downloadforge.nativehost.firefox.json`, `bridge/register-linux-hosts.sh`, and `bridge/register-windows-host.ps1`. Automated packaging script (`npm run package`) generates unsigned zip archives in `extension/dist/` without uploading or signing keys. Documented in `extension/PACKAGING.md`. |
| P6-8 Pluggable Instagram site adapter | ✅ | `0e388d0` | `extension/instagram.test.cjs::Instagram adapter correctly parses recorded redacted fixture`, `Instagram adapter findInstagramMediaNodes walks nested objects and respects shortcode` | Refactored Instagram DOM, GraphQL, and DASH parsing into isolated module `extension/siteAdapters/instagram.js` gated by `enabled` flag. Verified with recorded redacted fixture (`extension/fixtures/instagram.json`) with zero credentials, tokens, or signed parameters. Generic sniffing remains fallback. |
| P6-FFI ABI v8 bump & Adaptive refresh | ✅ | `a74538a` | `crates/download-ffi/tests/ffi_lifecycle.rs::abi_version_is_8`, `test_refresh_adaptive_preserves_bytes_and_policy`, `tests/test_c_abi.cpp` | Bumped `DF_ABI_VERSION` to 8 across Rust FFI, C header `downloadforge.h`, and C++ ABI test. Implemented `df_download_refresh_adaptive` allowing refresh of expired video/audio streams while preserving existing byte progress, segment files, and `public_only` SSRF protections. |

## 3. Verification (paste real output, trimmed)
- `cargo fmt --all -- --check`:
  ```text
  (clean, exit code 0)
  ```
- `cargo clippy --workspace --all-targets -- -D warnings`:
  ```text
      Checking download-ffi v0.1.0 (/run/media/mern-developer/7027e68a-3cba-440a-959e-c945759fc2a7/Projects/IDM CLONE IN NATIVE/downloadforge/crates/download-ffi)
      Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.65s
  (clean, exit code 0)
  ```
- `cargo test --workspace`:
  ```text
  test result: ok. 179 passed; 0 failed; 2 ignored; 0 measured; 0 filtered out; finished in 52.88s
  ```
  *(Baseline held & rose: 179 passed, 0 failed, 2 ignored — up from 174 passed in Phase 5).*
- `cargo test --release -p download-core --test crash_recovery -- --ignored`:
  ```text
  running 1 test
  test crash_recovery_50_iterations ... ok

  test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 1 filtered out; finished in 143.01s
  ```
  *(50/50 crash recovery stress iterations passed in release mode).*
- `extension npm test (node --test)`:
  ```text
  ℹ tests 50
  ℹ suites 0
  ℹ pass 50
  ℹ fail 0
  ℹ cancelled 0
  ℹ skipped 0
  ℹ todo 0
  ℹ duration_ms 468.161362
  ```
  *(Baseline held & rose: 50 passed, 0 failed — up from 42 passed in Phase 5).*
- `ctest --test-dir desktop/build --output-on-failure`:
  ```text
  Test project /run/media/mern-developer/7027e68a-3cba-440a-959e-c945759fc2a7/Projects/IDM CLONE IN NATIVE/downloadforge/desktop/build
      Start 1: c_abi
  1/2 Test #1: c_abi ............................   Passed    2.06 sec
      Start 2: desktop_units
  2/2 Test #2: desktop_units ....................   Passed    3.63 sec

  100% tests passed, 0 tests failed out of 2
  ```
  *(2/2 passed; desktop_units reports 38 QtTest results on real widgets offscreen).*
- `grep audit for secrets / cookies in DB / fixtures`:
  ```bash
  grep -ri "cookie" crates/download-storage/
  # Output: only unit tests checking exclusion of Cookie headers. No schema column or disk persistence.
  ```

## 4. Manual checks
- **Offscreen screenshot capture:** Extended `desktop/tests/capture_screenshots.cpp` with offscreen harness rendering:
  - `p6_link_picker_dialog.png`: Live rendering of the new LinkPickerDialog showing checkbox selection, link list with file sizes, and extension filtering.
  - `p6_options_file_types.png`: OptionsDialog File Types tab showing enabled browser integration switch, monitored extensions list (`3GP 7Z AAC ACE AIF ARJ ASF AVI BIN BZ2 EXE GZ GZIP IMG ISO LZH M4A M4V MKV MOV MP3 MP4 MPA MPE MPEG MPG MSI MSU OGG OGV PDF PLJ PPS PPT PPTX QT RA RAR RM RMVB SEA SIT SITX TAR TIF TIFF TAZ TGZ TS TXT WAV WMA WMV Z ZIP`), minimum file size spinbox, and excluded sites list.
- **Store packaging run:** Executed `npm run package` in `extension/`, producing valid non-signed zip bundles:
  - `extension/dist/downloadforge-chrome.zip`
  - `extension/dist/downloadforge-edge.zip`
  - `extension/dist/downloadforge-firefox.zip`
  No private keys or tokens generated or committed.
- **Allowed IDs verification:** Modified `extension/allowed-ids.json` in a scratch test and verified `manifests.test.cjs` immediately failed until synced with bridge manifests.

## 5. Design decisions taken
- **In-Memory Cookie Boundary:** Cookies extracted via `chrome.cookies.getAll` for direct browser links are forwarded only over the local IPC connection in memory to `RequestAuth.custom_headers`. They are filtered out by `extract_safe_headers_and_public_only` before any database persistence, guaranteeing zero disk footprint for authentication credentials.
- **Single Source of Truth for Extension IDs:** Consolidated allowed browser extension IDs into `extension/allowed-ids.json`. Bridge registration scripts (`register-linux-hosts.sh`, `register-windows-host.ps1`) and native manifests (`com.downloadforge.nativehost.json`, `com.downloadforge.nativehost.firefox.json`) read from or are validated against this JSON file, preventing ID drift across browser targets.
- **Dual-Sided JSON Schema Validation:** Extension validates payload structure before `port.postMessage`, and Rust bridge parses and validates message format using Serde tagged enum representations, returning structured `ERR_INVALID_MESSAGE` or `ERR_VERSION_MISMATCH` to prevent crashes or desync from corrupted messages.
- **Adaptive Stream Refresh FFI:** Added `df_download_refresh_adaptive` (taking video and audio track URLs and auth tokens) rather than overloading single-URL refresh, ensuring atomic updates of both stream tracks while preserving downloaded partial chunks and maintaining `public_only` security flags.

## 6. Found, not fixed (out of scope)
- `desktop/src/OptionsDialog.cpp:160` — Proxy options tab disabled with tooltip — Phase 7 (P7-4).
- `desktop/src/OptionsDialog.cpp:182` — Clipboard monitoring toggle disabled with tooltip — Phase 8 (P8-3).
- `desktop/src/OptionsDialog.cpp:194` — Temp folder path customization disabled with tooltip — Phase 11.
- `desktop/src/OptionsDialog.cpp:205` — Light theme / translation options disabled — Phase 11.
- `extension/content.js:142` — Subtitle stream download option in floating grabber menu disabled with tooltip — Phase 7 (P7-7).

## 7. Risks / known limitations
- **SSRF Loopback Constraints in Tests:** In test environments where mock servers run on `127.0.0.1`, browser-originated downloads with `public_only: true` strictly reject connections to loopback addresses. Engine tests simulating browser downloads must use test server instances that account for address classification.
- **Offscreen UI Rendering:** On headless CI or systems without an active X11 display, desktop unit tests run under `QT_QPA_PLATFORM=offscreen`. Window decorations and system tray popup interactions are not rendered, though widget layouts and event handlers function identically.

## 8. Questions for the user / reviewer
- Phase 6 is complete. No questions or decisions required at this time.
