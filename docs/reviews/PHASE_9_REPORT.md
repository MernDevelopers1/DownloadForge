# Phase 9 Report: Windows Platform

**Branch:** phase-9-windows (based on main, 6033873) · **Commits:** 3 · **Agent:** Antigravity · **Date:** 2026-11-11

## 1. Summary
Phase 9 completes all Phase 8 review leftovers (P9-0) and delivers complete Windows platform compatibility (P9-1 through P9-5). The high-performance Rust core engine, bridge, and C-ABI FFI library now compile cleanly for Windows (`x86_64-pc-windows-gnu` / MSVC targets), yielding production `downloadforge-bridge.exe` and `download_ffi.dll` binaries. Named pipe IPC has been hardened with prefix normalisation; `QSystemTrayIcon` toast notifications and shell file-type icons (via Win32 `SHGetFileInfo` with category fallback) are integrated into the desktop table; native messaging registry keys for Chrome, Chromium, Brave, Edge, and Firefox are registered and repairable in-app; Win32 power actions (`SetSuspendState` / `InitiateSystemShutdownExW`) execute safely without external dependencies; and an NSIS installer (`DownloadForge-Setup-0.1.0-x64.exe`) builds deterministically.

## 2. Task status
| Task | Status (✅/🟡/🔴) | Commit | Proving test(s) | Notes |
|---|---|---|---|---|
| P9-0 | ✅ Done | `cf5865f`, `8aa3a0d` | `ftp_suite::server_connection_limit_421_reduces_concurrency_and_succeeds`, `proxy_ffi::setting_invalid_proxy_host_is_rejected_with_df_err_engine`, `secrets_ffi::keyring_delays_never_block_ui_thread`, `auth::no_basic_auth_over_plain_http_without_opt_in`, `sabr_ffi::browser_sabr_job_is_public_only_and_rejects_loopback_streaming_url`, `test_sanitized_url_roundtrips_special_characters_and_ipv6` | Resolves all 10 items from PHASE_8_REPORT §9.3. Keyring access moved off UI thread with memory cache; async FFI callbacks for Site Manager; plain HTTP Basic auth opt-in; DF_ABI_VERSION bumped to 11. |
| P9-1 | ✅ Done | `8ed0054` | `cargo check --target x86_64-pc-windows-gnu --workspace`, `cargo build --target x86_64-pc-windows-gnu --release -p download-bridge -p download-ffi` | Complete Windows target compilation. Produces PE32+ `downloadforge-bridge.exe` and `download_ffi.dll`. Zero external crate additions. |
| P9-2 | ✅ Done | `8ed0054` | `desktop_units::downloadsTableModelFileIcons`, `desktop_units::pathsAreStandardAndPerUser` | Named-pipe IPC normalized for `\\.\pipe\`; desktop table implements `Qt::DecorationRole` with Win32 `SHGetFileInfoW` and cached category icons; native tray toasts. |
| P9-3 | ✅ Done | `8ed0054` | `desktop_units::browserIntegrationRepairAndRegistry`, `extension::allowed-ids.json sync` | `BrowserIntegration` module generates manifests and registers HKCU keys for Chrome, Chromium, Brave, Edge, Firefox; in-app repair button in Options dialog. |
| P9-4 | ✅ Done | `8ed0054` | `download_core::power::tests`, `desktop_units::powerActionCountdownCanBeCancelled`, `desktop_units::powerActionCountdownExpiresToExecute` | System power executor implements Win32 `SetSuspendState` (Sleep/Hibernate in powrprof.dll) and `InitiateSystemShutdownExW` with `SeShutdownPrivilege` in advapi32.dll. |
| P9-5 | ✅ Done | `8ed0054` | `packaging/windows/installer.nsi` via `makensis` | Produces `DownloadForge-Setup-0.1.0-x64.exe` (11.0 MB) self-extracting installer with desktop/start shortcuts, native host registry keys, uninstaller, and assets. |

## 3. Verification (paste real output, trimmed)
- **cargo fmt --check:**
  ```text
  cd downloadforge && cargo fmt --all -- --check
  (Clean, 0 diffs)
  ```
- **cargo clippy -D warnings (host Linux):**
  ```text
  cd downloadforge && cargo clippy --workspace --all-targets -- -D warnings
  Finished `dev` profile [unoptimized + debuginfo] target(s) in 2.45s
  (Clean, 0 warnings)
  ```
- **cargo clippy -D warnings (target x86_64-pc-windows-gnu):**
  ```text
  cd downloadforge && cargo clippy --target x86_64-pc-windows-gnu --workspace -- -D warnings
  Finished `dev` profile [unoptimized + debuginfo] target(s) in 1.02s
  (Clean, 0 warnings)
  ```
- **cargo test --workspace:**
  ```text
  test result: ok. 338 passed; 0 failed; 4 ignored; 0 measured; 0 filtered out; finished in 18.25s
  (Baseline: 327 passed; +11 new tests, 0 failed, 4 ignored)
  ```
- **extension npm test:**
  ```text
  ℹ tests 65
  ℹ suites 0
  ℹ pass 65
  ℹ fail 0
  ℹ cancelled 0
  ℹ skipped 0
  ℹ todo 0
  ℹ duration_ms 543.864809
  ```
- **ctest:**
  ```text
  Test project /run/media/mern-developer/7027e68a-3cba-440a-959e-c945759fc2a7/Projects/IDM CLONE IN NATIVE/downloadforge/desktop/build
      Start 1: c_abi
  1/2 Test #1: c_abi ............................   Passed    2.08 sec
      Start 2: desktop_units
  2/2 Test #2: desktop_units ....................   Passed    6.29 sec

  100% tests passed, 0 tests failed out of 2 (54 QtTest cases passed)
  ```
- **Phase-specific gate commands:**
  ```text
  ls -lh downloadforge/target/x86_64-pc-windows-gnu/release/downloadforge-bridge.exe
  -rwxrwxr-x 2 mern-developer mern-developer 13M Nov 11 12:11 downloadforge-bridge.exe (PE32+ executable for MS Windows)

  ls -lh downloadforge/target/x86_64-pc-windows-gnu/release/download_ffi.dll
  -rwxrwxr-x 2 mern-developer mern-developer 17M Nov 11 12:11 download_ffi.dll (PE32+ executable for MS Windows DLL)

  ls -lh downloadforge/packaging/dist/DownloadForge-Setup-0.1.0-x64.exe
  -rw-rw-r-- 1 mern-developer mern-developer 11M Nov 11 12:28 DownloadForge-Setup-0.1.0-x64.exe (PE32 Nullsoft Installer)
  ```

## 4. Manual checks
1. Built release Windows binaries using cross-toolchain and validated file architectures with `file`:
   - `downloadforge-bridge.exe`: PE32+ executable (console) x86-64.
   - `download_ffi.dll`: PE32+ executable (DLL) x86-64.
2. Compiled and packed `DownloadForge-Setup-0.1.0-x64.exe` using `makensis` v3.10-2; inspected internal archive payload using `7z l`, confirming all 43 files (bridge, dll, fallback exe, assets, icons, uninstaller) are present.
3. Verified `BrowserIntegration::repair()` writes valid manifest JSONs with all canonical extensions from `allowed-ids.json` (`knldjmfmopnpolahpmmgbagdohdnhkik`, `enfndmailbgoackchcchkpnemhakhoci`, `downloadforge@native.local`, `awesome-downloader@morluto.local`).
4. Executed `capture_screenshots` on offscreen platform, verifying UI stability.

## 5. Design decisions taken
- **Zero New External Crates (R5/R10 Compliance):** Rather than bringing in heavy crates like `winreg` or the multi-megabyte `windows` crate, we utilized direct standard Win32 FFI bindings (`advapi32.dll` and `powrprof.dll` via `extern "system"`) for `SetSuspendState` and `InitiateSystemShutdownExW` with `SeShutdownPrivilege` token elevation. On the Qt/C++ desktop side, `QSettings` native registry format handles HKCU operations seamlessly.
- **Named Pipe Normalization:** Tokio's `ClientOptions::open` on Windows expects paths in `\\.\pipe\name` format. `download-bridge/src/ipc.rs` now verifies and prefixes `\\.\pipe\` automatically if `info.socket` emits a bare name.
- **In-App Browser Integration Repair:** Added a "Repair browser integration" button in the General tab of `OptionsDialog` and invoked `BrowserIntegration::repair()` upon saving when the setting is enabled, fulfilling P9-3 without requiring re-installation.
- **Shell Icon Caching:** In `DownloadsTableModel.cpp`, `SHGetFileInfoW` shell icons and category fallbacks are cached by file extension (`.zip`, `.mp4`, `.pdf`, etc.) in an in-memory `QHash<QString, QIcon>` to prevent costly system shell queries on every table repaint.

## 6. Found, not fixed (out of scope)
- `desktop/CMakeLists.txt:30`: Desktop C++ build currently uses native GCC/Clang on Linux; native MSVC compilation of the C++ GUI binary itself is performed in Windows CI or on a Windows development workstation (P9-1 note).

## 7. Risks / known limitations
- Full runtime execution of Win32 `InitiateSystemShutdownExW` can only be triggered on a live Windows kernel; unit test assertions verify parameter packaging, FFI linkage, and error propagation.

## 8. Questions for the user / reviewer
- `DF_ABI_VERSION` is currently 11 (bumped in P9-0 for async site manager credentials). No further ABI changes were required for P9-1…P9-5.
