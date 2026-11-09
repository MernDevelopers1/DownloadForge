# DownloadForge: Session Continuity & Next Chat Prompt

> **Workspace Root:** `/run/media/mern-developer/7027e68a-3cba-440a-959e-c945759fc2a7/Projects/IDM CLONE IN NATIVE`  
> **Active Implementation Directory:** `downloadforge/` (its own git repository)  
> **Current Branch:** `phase-8-power-tools` at `aef069d` (all Phase 8 tasks completed & verified)  
> **Reference Directories (Read-Only):** `awesome-downloader-main/`, `Sample/`  
> **Core Instruction Documents:** `DOCS/DownloadForge_Agent_Execution_Prompt.md`, `DOCS/DownloadForge_Master_Implementation_Plan.md`, `AGENTS.md`, `GEMINI.md`

---

## 1. Project Identity & Architecture Directives

1. **Native Desktop Only (Zero Web Tech in Desktop UI):**
   - The desktop interface (`desktop/`) is strictly **C++20 / Qt 6** built with CMake, linking directly to the Rust core engine via `crates/download-ffi` and `include/downloadforge.h`.
   - **Never** generate HTML, CSS, JavaScript, or Electron for the desktop app.
2. **Shared Engine (Rust + Tokio):**
   - Dynamic chunk segmentation, worker pool, SQLite WAL persistence, Range requests, native HLS/DASH/FTP/SABR/Torrents.
3. **SSRF Security & Untrusted Input (Contract A5.15):**
   - Any external URL (browser, clipboard, drop, spider, CLI, import) must retain `public_only = true` (loopback, link-local, and private subnets strictly blocked at URL, DNS, and redirect level).
4. **Third-Party Dependency Rule (R5/R10):**
   - Never add new crates without asking the user first (`AskUserQuestion`) explaining why and detailing the in-house alternative.
5. **Phase Review Reports:**
   - Detailed reports in `downloadforge/docs/reviews/PHASE_<N>_REPORT.md` following the canonical Part D format with real command outputs.

---

## 2. Completed Phase Summary & Verified Baselines

### Phase Progress to Date:
- **Phase 0:** Stabilization & core invariants.
- **Phase 1:** Persistence & crash recovery (SQLite WAL, atomic sync).
- **Phase 2:** API contract, versioned errors, state machine modeling.
- **Phase 3:** Core IDM engine features (speed limiter, per-host limits, content-disposition, duplicate policy).
- **Phase 4:** Desktop UI parity (Qt6 toolbar, tree, table, visualizer, options dialog).
- **Phase 5:** Multi-queue manager, clock scheduler, synchronization queues, power actions.
- **Phase 6:** Browser integration parity (interception rules, cookies, link picker, bridge validation).
- **Phase 7:** "Download anything" protocols (native HLS, DASH, in-house FTP/FTPS, proxy, keyring auth, subtitles/conversions, yt-dlp, optional torrents).
- **Phase 8:** Bulk & power-user tools:
  - **P8-0a:** Deleted regex MPD parsing; inline DASH manifest sent over bridge `protocolVersion: 2`; `df_download_add_dash_manifest` persists across restarts.
  - **P8-0b:** SABR browser session refresh & offline e2e test.
  - **P8-0c:** Handled all Phase 7 §9.3 leftovers (FTP 421 backoff, FTPS TLS reuse, proxy host validation, yt-dlp `--proxy`, off-UI keyring, plain HTTP Basic auth restrictions, segment retry, stripped creds).
  - **P8-1:** Batch download dialog with wildcard expansion (`[001-250]`, `[a-z]`, step size) & live preview.
  - **P8-2:** URL list import/export (.txt, .lst, .csv) & full JSON export.
  - **P8-3:** Clipboard monitor with toast notifications for monitored extensions.
  - **P8-4:** Always-on-top, frameless Cyber-Industrial drop-target window.
  - **P8-5:** In-house Site Grabber crawler with depth, same-domain, regex filters, and robots.txt politeness.
  - **P8-6:** CLI IPC forwarding (`downloadforge --add ...`) over authenticated `QLocalSocket`.
  - Report: `downloadforge/docs/reviews/PHASE_8_REPORT.md`. Current ABI version: **10**.

### Verified Baselines (All Green):
- `cargo test --workspace`: **305 passed, 0 failed, 4 ignored**
- `cargo test -p download-ffi --features torrent --test torrent_ffi`: **1 passed** (offline)
- Crash Gate: `cargo test --release -p download-core --test crash_recovery -- --ignored`: **50/50 passed** (97.87 s)
- Extension Suite: `cd extension && npm test`: **65 passed, 0 failed**
- Desktop CTest: `ctest --test-dir desktop/build`: **2/2 passed** (**50/50 QtTest cases passed**)
- Formatting & Clippy: `cargo fmt --all -- --check` & `cargo clippy --workspace --all-targets -- -D warnings` (clean, also with `--features torrent`)
- Path Check: `grep -rnE "/run/media|/tmp/downloadforge|/home/mern-developer" crates desktop/src include`: Clean (no hardcoded paths)

---

## 3. Immediate Next Steps for the New Chat

1. **Review & Merge Phase 8:**
   - Wait for reviewer (Claude Code / User) approval on branch `phase-8-power-tools`.
   - Once approved, merge `phase-8-power-tools` into `main`.
2. **Upcoming Phase: PHASE 9 — Windows Platform Support**:
   - Reference: `DOCS/DownloadForge_Master_Implementation_Plan.md` (Phase 9) & `DOCS/DownloadForge_Agent_Execution_Prompt.md`.
   - Branch: `phase-9-windows` created from `main`.
   - Tasks:
     - **P9-1:** Windows build of desktop app (MSVC + Qt 6), building `download_ffi.dll` and `downloadforge-bridge.exe`. Check `cargo check --target x86_64-pc-windows-msvc` / `-gnu`.
     - **P9-2:** Named-pipe IPC on Windows (`\\.\pipe\downloadforge-...`), Windows toast notifications, registry `Run` key for autostart, native file icons via `SHGetFileInfo`.
     - **P9-3:** Native messaging registry keys (HKCU) for Chrome, Edge, Brave, and Firefox written by installer and repaired by app.
     - **P9-4:** Power actions through Win32 APIs (`SetSuspendState`, `InitiateSystemShutdownEx`).
     - **P9-5:** Windows NSIS installer script (`.nsi`) producing clean installer `.exe`.

---

## 4. Copy-Paste Starter Prompt for the New Chat

```text
You are continuing the native redevelopment of DownloadForge. Work strictly inside downloadforge/ (its own git repository).

1. Read downloadforge/docs/reviews/SESSION_OVERVIEW.md and downloadforge/docs/reviews/PHASE_8_REPORT.md.
2. Review the verified baselines:
   - Rust: 305 passed, 0 failed, 4 ignored
   - Torrent: 1 passed
   - Crash gate: 50/50 passed
   - Extension: 65 passed
   - CTest: 2/2 (50 QtTest units passed)
   - Formatting & clippy: clean
   - DF_ABI_VERSION: 10
3. Check the branch state: phase-8-power-tools has completed all P8 tasks. If approved, merge into main and begin Phase 9 ("Windows Platform Support") on branch phase-9-windows following DOCS/DownloadForge_Agent_Execution_Prompt.md.
4. Remember:
   - Desktop UI is strictly native C++/Qt (zero HTML/JS/Electron).
   - Zero new external dependencies without explicit user confirmation (R5/R10).
   - Every external URL keeps public_only (A5.15).
   - Never commit to main directly; follow the Part B task loop for every task.
```
