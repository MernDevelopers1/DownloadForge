# DownloadForge: New Chat Handover & Quickstart

> **Workspace Root:** `/run/media/mern-developer/7027e68a-3cba-440a-959e-c945759fc2a7/Projects/IDM CLONE IN NATIVE`  
> **Active Implementation Directory:** `downloadforge/` (its own git repository)  
> **Current Branch:** `phase-8-power-tools` at `aef069d`  
> **Date:** 2026-11-09  

---

## 1. Current State & Baselines

Phase 8 ("Bulk and power-user tools") is **100% complete, verified, and committed** on `phase-8-power-tools`:
- **P8-0a:** Inline DASH manifest over bridge `protocolVersion: 2`, `df_download_add_dash_manifest`, regex MPD parsing removed.
- **P8-0b:** SABR browser session refresh with offline end-to-end test.
- **P8-0c:** Handled Phase 7 §9.3 leftovers (FTP 421 backoff, FTPS session reuse, proxy host validation, yt-dlp `--proxy`, off-UI keyring, plain HTTP Basic auth restrictions, segment retry, stripped creds).
- **P8-1:** Batch download dialog with wildcard expansion (`[001-250]`, `[a-z]`, step size) & live preview.
- **P8-2:** URL list import/export (.txt, .lst, .csv) & full JSON export.
- **P8-3:** Clipboard monitor with toast notifications for monitored extensions.
- **P8-4:** Always-on-top, frameless Cyber-Industrial drop-target window.
- **P8-5:** In-house Site Grabber spider with depth, same-domain, filter patterns, and robots.txt politeness.
- **P8-6:** CLI IPC forwarding (`downloadforge --add ...`) over authenticated `QLocalSocket`.
- **DF_ABI_VERSION:** Bumped to **10**.
- **Report:** [`downloadforge/docs/reviews/PHASE_8_REPORT.md`](file:///run/media/mern-developer/7027e68a-3cba-440a-959e-c945759fc2a7/Projects/IDM%20CLONE%20IN%20NATIVE/downloadforge/docs/reviews/PHASE_8_REPORT.md).

### Verified Test Metrics:
- `cargo test --workspace` → **305 passed, 0 failed, 4 ignored**
- `cargo test -p download-ffi --features torrent --test torrent_ffi` → **1 passed (offline)**
- `cargo test --release -p download-core --test crash_recovery -- --ignored` → **50/50 passed (97.87 s)**
- `cd extension && npm test` → **65 passed, 0 failed**
- `ctest --test-dir desktop/build` → **2/2 passed (50/50 QtTest unit tests passed)**
- `cargo fmt --all -- --check` & `cargo clippy --workspace --all-targets -- -D warnings` → **clean**
- Path grep check → **clean (zero hardcoded paths)**

---

## 2. Invariable Project Rules

1. **Native Desktop Only:** Desktop UI is strictly **C++20 / Qt 6** with CMake linking to `libdownload_ffi`. Zero Electron / HTML / Web tech.
2. **SSRF Security:** Any external URL must keep `public_only = true` (Contract A5.15).
3. **No Unasked Crates:** Always ask before adding dependencies (`AskUserQuestion`) explaining in-house alternatives (R5/R10).
4. **Never Commit Directly to `main`:** Work on phase branches (`phase-8-power-tools`, `phase-9-windows`).

---

## 3. Copy-Paste Prompt to Start Your Next Chat

Copy and paste the block below into your new chat:

```text
You are continuing the native redevelopment of DownloadForge. Work strictly inside downloadforge/ (its own git repository).

1. Read downloadforge/docs/reviews/SESSION_OVERVIEW.md and downloadforge/docs/reviews/PHASE_8_REPORT.md.
2. Verified baselines at current HEAD (phase-8-power-tools at aef069d):
   - Rust workspace: 305 passed, 0 failed, 4 ignored
   - Torrent offline test: 1 passed
   - Crash gate: 50/50 passed (97.87 s)
   - Extension test suite: 65 passed, 0 failed
   - CTest desktop units: 2/2 passed (50/50 QtTest cases)
   - Format and clippy: clean
   - DF_ABI_VERSION: 10
3. All Phase 8 tasks (P8-0 through P8-6) are complete and verified. Check with the user if phase-8-power-tools is reviewed and approved for merge into main.
4. If approved and merged, proceed with PHASE 9 ("Windows Platform Support") on branch phase-9-windows following DOCS/DownloadForge_Agent_Execution_Prompt.md.
5. Invariable constraints:
   - Native C++/Qt desktop UI only (zero HTML/JS/Electron).
   - Never add external crates without asking first (R5/R10).
   - Maintain public_only policy on all external URLs (A5.15).
   - Follow the Part B loop for every task and verify with tests before committing.
```
