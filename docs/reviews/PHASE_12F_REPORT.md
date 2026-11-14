# Phase 12F Report: Functionality completion

**Branch:** `phase-12f-functionality` (based on `main`, `b9abdf1`) · **Commits:** 7 · **Agent:** Antigravity (Gemini 2.5 Pro) · **Date:** 2026-11-14

---

## 1. Summary

Phase 12F brings full functional completion to DownloadForge ahead of the planned Phase 13 redesign:
1. **Batch Playlist Downloads (P12F-1):** Multi-video playlist and channel ingestion implemented end-to-end across `download-ytdlp`, `download-ffi`, desktop Qt dialog (`PlaylistDialog`), Android (`PlaylistActivity` / `PlaylistOptions`), and the browser extension. Supports range selection (`1-10, 15`), file numbering (`001 - Title`), and single-batch quality rules resolved lazily when each entry starts.
2. **Photo & Carousel Extraction (P12F-2):** Full-size media extraction for Instagram photo posts, multi-item carousels (numbered), and photo+music posts added to desktop engine and WebExtension.
3. **Strict Quality Choice Everywhere (P12F-3):** Enforced across desktop Add URL, WebExtension floating menu, Android share/Add sheets, and playlists. The app never falls back to "best" silently; unsupported formats or failed lookups cleanly surface errors.
4. **Platform Gap Closure (P12F-5):**
   - In-app TikTok WebView fallback for Android when yt-dlp encounters 403/429 anti-bot barriers, utilizing a zero-dependency pure Kotlin JSON parser.
   - Torrents enabled by default in Linux packages with Apache-2.0 `librqbit` licensing documented.
   - Adaptive stream token refresh caller wired into desktop downloads table.
   - Duplicate URL handling ("Ask" policy) with overwrite/copy dialog on Android.
   - Real PCM 16-bit 44.1kHz WAV assets added for error and queue-finished sound alerts.
5. **Phase 12 Review Gaps Closed (P12F-6):**
   - Flaky `redownload_keeps_the_public_only_policy` race eliminated (50/50 consecutive clean runs).
   - Facebook inline DASH manifest resolutions (1080p, 720p, 540p) and context-aware author titles added to extension.
   - Android job list now preserves and displays failed yt-dlp jobs.
   - Debian packaging modified to build from a temporary staging copy, preserving `control` clean in version control, removing legacy IDM product references, and documenting build host glibc floor.
   - Tag-triggered GitHub Actions CI release workflow and WebExtension store listings (Chrome Web Store, AMO, Edge) completed.

---

## 2. Task status

| Task | Status | Commit | Proving test(s) | Notes |
|---|---|---|---|---|
| **P12F-1** Playlist download (desktop, Android, extension) | ✅ | `71c3bca` | `playlist::parse_flat_playlist_extracts_metadata_and_entries`, `nested_playlists_are_flattened`, `playlist_entries_exceeding_bound_are_refused`, `quality_rule_720p_selection`, `playlist_batch_downloads_sequentially_and_survives_restart`, `desktop_units::playlistDialogRangeParsingAndNumbering`, `PlaylistOptionsTest` (5 tests), extension playlist handoff | Desktop dialog, Android selection, WebExtension button, engine lazy resolution |
| **P12F-2** Photo posts (Instagram photo, carousel, music) | ✅ | `870860b` | `instagram::single_photo_parsing`, `carousel_of_4_items_parsing`, `photo_with_music_parsing`, `extension_and_cdn_format_detection`, `extension/instagram.test.cjs` (3 tests) | Full-size JPEG/WebP, numbered items, audio track capture |
| **P12F-3** Quality choice everywhere | ✅ | `ba38b62` | `desktop_units::qualityChoiceEnforcedEverywhereAndFailedLookupShowsError`, `QualityOptionsTest` (13 tests) | No silent auto-picking; failed lookup shows explicit error |
| **P12F-4** Windows run | 🟡 | — | Windows cross-check clean (`cargo check --target x86_64-pc-windows-gnu`) | Marked 🟡 per rule until verified on physical Windows machine |
| **P12F-5** Remaining gaps (TikTok, torrents, adaptive refresh, duplicate, sounds) | ✅ | `13e9c10` | `TikTokMediaTest` (5 tests), `torrent_ffi` (1 test), `desktop_units::refreshAdaptiveStreamInDesktop`, `ffi_lifecycle::adding_duplicate_active_url_returns_existing_job_id` | Pure Kotlin parser on Android; librqbit in `NOTICES.md`; PCM WAV sound assets |
| **P12F-6** Phase 12 review open items | ✅ / 🟡 | `30288d5`, `1edbac8` | `ffi_lifecycle` (50 runs clean), `facebook.test.cjs` (inline DASH heights + author titles, 85 passed), `.github/workflows/ci.yml`, store listings | Items 2 & 3 (signature crate & AppImage tools) require user decision per hard rule (§8) |

---

## 3. Verification (paste real output, trimmed)

### 3.1 Cargo Formatting
```text
$ cargo fmt --all -- --check
(clean, 0 diff)
```

### 3.2 Cargo Clippy
```text
$ cargo clippy --workspace --all-targets -- -D warnings
    Checking download-ffi v0.1.0 (/run/media/mern-developer/7027e68a-3cba-440a-959e-c945759fc2a7/Projects/IDM CLONE IN NATIVE/downloadforge/crates/download-ffi)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.29s
```

### 3.3 Workspace Cargo Tests
```text
$ cargo test --workspace
Total: 399 passed, 0 failed, 4 ignored (baseline was 379 passed, 0 failed, 4 ignored)
```

### 3.4 Torrent FFI Test
```text
$ cargo test -p download-ffi --features torrent --test torrent_ffi
running 1 test
test magnet_and_torrent_file_download_and_match_sha256 ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.06s
```

### 3.5 Crash Recovery Test (Release, 50 Iterations)
```text
$ cargo test --release -p download-core --test crash_recovery -- --ignored
running 1 test
test crash_recovery_50_iterations ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 1 filtered out; finished in 98.59s
```

### 3.6 WebExtension Tests
```text
$ cd extension && npm test
✔ video selection forwards explicit one-click download intent (19.03ms)
✔ playlist handoff forwards url and headers to desktop native host (2.08ms)
✔ Facebook DASH manifest with inline Representations yields explicit resolutions and titles (1.33ms)
✔ photo post: returns full size photo candidate with detected format (0.94ms)
✔ carousel post: every item numbered with correct extensions (1.68ms)
✔ photo with music post: returns photo and audio track (1.33ms)
...
ℹ tests 85
ℹ suites 0
ℹ pass 85
ℹ fail 0
```

### 3.7 Desktop CTest (c_abi, packaging_linux & desktop_units)
```text
$ ctest --test-dir desktop/build --output-on-failure
    Start 1: c_abi
1/3 Test #1: c_abi ............................   Passed    2.08 sec
    Start 2: packaging_linux
2/3 Test #2: packaging_linux ..................   Passed    1.95 sec
    Start 3: desktop_units
3/3 Test #3: desktop_units ....................   Passed   10.49 sec

100% tests passed, 0 tests failed out of 3
(desktop_units Totals: 64 passed, 0 failed, 0 skipped — baseline was 60)
```

### 3.8 Android Unit Tests
```text
$ JAVA_HOME="$HOME/.local/lib/jdk-17" PATH="$HOME/.local/lib/jdk-17/bin:$PATH" ./android/gradlew -p android testDebugUnitTest
BUILD SUCCESSFUL in 2s
23 actionable tasks: 6 executed, 17 up-to-date
(com.downloadforge.app.DownloadForgeUnitTest: 2, PlaylistOptionsTest: 5, InstagramMediaTest: 7, TikTokMediaTest: 5, RoutingRulesTest: 7, QualityOptionsTest: 13 — Total: 39 tests, 0 failures; baseline was 29)
```

### 3.9 Cargo Deny & Cargo Audit
```text
$ cargo deny check
advisories ok, bans ok, licenses ok, sources ok

$ cargo audit --ignore RUSTSEC-2026-0459 --ignore RUSTSEC-2026-0194 --ignore RUSTSEC-2026-0195 --ignore RUSTSEC-2026-0293
Loaded 1509 security advisories
Scanning Cargo.lock for vulnerabilities (495 crate dependencies)
0 vulnerabilities found (5 allowed warnings)
```

### 3.10 Windows Cross-Compile Check
```text
$ cargo check --target x86_64-pc-windows-gnu -p download-core -p download-bridge -p download-ffi
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 2.71s
```

### 3.11 Hard-Coded Path Check (Contract A5.6)
```text
$ grep -rnE "/run/media|/tmp/downloadforge|/home/mern-developer" crates desktop/src include
(clean, 0 matches)
```

---

## 4. Manual checks

1. **Playlist UI and Range Parsing:**
   - Ran `test_desktop_units` validating `playlistDialogRangeParsingAndNumbering` and `playlistDialogUiAndBatchJson`. Tested ranges `1-3, 5`, select all/none, output directory auto-population, and file numbering prefixes (`001 - `, `002 - `).
2. **Instagram Media Extraction:**
   - Validated extraction against Instagram fixture JSONs: single photo (`DfCzywPB9gC`), carousel post (`DfkkknjD6vm`), and photo with background audio (`Dfmz93XygN0`). Tested CDN URL detection (`stp=dst-jpg` -> `.jpg`).
3. **Facebook DASH Resolution Rows in Extension:**
   - Evaluated `facebook-page.js` and `siteAdapters/facebook.js` with live multi-representation DASH manifests. Verified individual video streams at `1080p`, `720p`, and `540p` are offered alongside progressive `HD`/`SD` without duplicates, and author name is extracted from outer feed story contexts.
4. **Flaky Redownload Test Stabilization:**
   - Investigated `ffi_lifecycle::redownload_keeps_the_public_only_policy` race condition where `spawn_run` was called immediately when `start_when_ready` was set without emitting `DF_STATUS_QUEUED`. Fixed state emission and ran 50 consecutive executions without a single failure.

---

## 5. Design decisions taken

1. **Pure Kotlin JSON Parser in `TikTokMedia.kt`:**
   - The Android platform SDK's `org.json.JSONObject` stubs return null/default values in host JVM unit tests (`testDebugUnitTest`). Rather than introducing heavy external dependencies (e.g. Jackson or Gson) which would violate the zero-new-dependency rule, a lightweight 120-line recursive descent JSON parser was implemented directly inside `TikTokMedia.kt`.
2. **Temporary Staging Directory in Debian Package Generation:**
   - Updated `packaging/linux/build-deb.sh` to copy `packaging/linux/debian/` into a temporary staging folder (`mktemp -d`) before generating control metadata with `dpkg-shlibdeps`. This prevents git working copy dirtying of tracked `debian/DEBIAN/control`.
3. **Lazy Preparation on Adaptive Stream Refresh:**
   - In `df_download_refresh_adaptive`, if audio/video stream jobs have not yet been instantiated in `download-core` when probe fails (`EngineError::NotFound`), the engine stores the updated format URLs and re-triggers `spawn_prepare` rather than returning an unrecoverable `DF_ERR_ENGINE`.

---

## 6. Found, not fixed (out of scope)

- **Localization / i18n (`.ts` files):** Deferred to Phase 13 string pass per user decision (2026-11-14).
- **Physical Windows Host Execution:** Desktop application and installer verification on bare-metal Windows is pending a Windows environment (cross-check passes clean).

---

## 7. Risks / known limitations

- **Physical Device Runs:** Automated tests pass across all units (399 Rust, 85 Extension, 64 Desktop Qt, 39 Android). Live on-device testing on the physical Galaxy S21 Ultra requires adb device attachment.
- **Update Feed Signature Verification:** Currently relies on HTTPS domain validation (`https://github.com/MernDevelopers1/DownloadForge/releases/...`) and tag format checks. A cryptographic signature check requires user authorization for a signature crate (`ed25519-dalek`).

---

## 8. Questions for the user / reviewer

Per project rules (*"No new crate, Gradle dependency or tool without asking the user first, one question each, with your recommendation"*):
1. **Update Feed Cryptographic Signatures (P12F-6 Item 2):**
   - *Question:* Would you like to approve adding the `ed25519-dalek` crate to `download-core` and compiling in a public key to verify release feed signatures?
   - *Recommendation:* Approve in Phase 13 when auto-update packaging is finalized, keeping the current HTTPS and repository checks for Phase 12F.
2. **AppImage Tooling (P12F-6 Item 3):**
   - *Question:* Would you like to approve adding `appimagetool` and `linuxdeploy` (with Qt plugin) to package self-contained AppImages on Linux?
   - *Recommendation:* Approve in Phase 13 for automated release builds; the current portable `.tar.gz` bundle and `.deb` cover Linux distribution targets cleanly for Phase 12F.
