# DownloadForge: Session Continuity & Chat Overview

> **Workspace:** `/run/media/mern-developer/7027e68a-3cba-440a-959e-c945759fc2a7/Projects/IDM CLONE IN NATIVE/downloadforge`  
> **Repository State:** Branch `main` at `45c5f18` (Phase 6 merged & reviewed)  
> **Next Up:** **Phase 7: "Download Anything" Protocols**  
> **Canonical Guide:** `DOCS/DownloadForge_Agent_Execution_Prompt.md`

---

## 1. Project Context & Rules

- **Identity:** Native redevelopment of Internet Download Manager (IDM). Primary folder: `downloadforge/`. Read-only reference: `awesome-downloader-main/`.
- **Desktop UI Stack:** Native **C++ / Qt6** linking to Rust core engine via `crates/download-ffi` (`include/downloadforge.h`). Zero Electron / HTML / Web tech for desktop.
- **Rules:**
  - Never commit directly to `main`; always work on the phase feature branch (`phase-7-protocols`).
  - Follow the Task Loop (test first R2, verify baselines, commit atomically).
  - Stop and ask user before adding external crates/dependencies (R5/R10) or doing store uploads/signing.
  - Contracts A5.1–A5.20 must stay green.

---

## 2. Status & Verified Test Baselines

All phases 0 through 6 are **complete, reviewed, and merged into `main`**:
- **Phase 0:** Stabilization & core engine invariants.
- **Phase 1:** Persistence & crash recovery (SQLite WAL, atomic file sync).
- **Phase 2:** API contract, versioned errors, and state machine modeling.
- **Phase 3:** IDM engine features (Speed limiter, dynamic chunking, duplicate handling, refresh URL).
- **Phase 4:** Desktop UI parity (Qt6 MainWindow, table, options, visualizer, dialogs).
- **Phase 5:** Queues, deterministic clock scheduler, power actions, synchronization queue.
- **Phase 6:** Browser integration parity (Interception rules, Alt-click bypass, in-memory cookies, link picker dialog, floating grabber, MV3 dual-schema validation, Instagram adapter, unsigned store packaging). `DF_ABI_VERSION` is **8**.

### Current Baseline Metrics:
- **Rust Workspace Tests:** `cargo test --workspace` → **179 passed, 0 failed, 2 ignored**
- **Crash Recovery Gate:** `cargo test --release -p download-core --test crash_recovery -- --ignored` → **50/50 passed**
- **Extension Tests:** `cd extension && npm test` → **50 passed, 0 failed**
- **Desktop CTest:** `ctest --test-dir desktop/build --output-on-failure` → **2/2 passed** (38 QtTest unit tests on real offscreen widgets)
- **Linters:** `cargo fmt --all -- --check` & `cargo clippy --workspace --all-targets -- -D warnings` → **clean**

---

## 3. Next Phase: Phase 7 ("Download Anything" Protocols)

- **Crates / Scope:**
  - `P7-1`: Native HLS engine (`crates/download-hls`): Master/media playlist parsing, AES-128 decryption, parallel segment fetching, per-segment resume, remove C++ FFmpeg subprocess path.
  - `P7-2`: Native MPEG-DASH engine (`crates/download-dash`): MPD parsing, segment fetching, muxing.
  - `P7-3`: FTP/FTPS resume & multi-connection downloads (`suppaftp`).
  - `P7-4`: Proxy support (HTTP/HTTPS/SOCKS5, system proxy, PAC).
  - `P7-5`: Auth (Digest/NTLM, OS keyring credential storage).
  - `P7-6`: yt-dlp fallback backend (optional extended site support).
  - `P7-7`: Subtitles & media conversion (WebVTT/SRT, MP3/M4A encoding).
  - `P7-8`: Pluggable Site Adapters registry.
  - `P7-9`: SABR resume, retry & session refresh.

