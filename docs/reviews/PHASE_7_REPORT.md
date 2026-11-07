# Phase 7 Report: "Download anything" protocols

**Branch:** phase-7-protocols (based on main, 45c5f18) · **Commits:** 13 · **Agent:** Antigravity (P7-1, P7-2), then Claude Code / Claude Opus 5.5 (fixes, P7-3 … P7-10) · **Date:** 2026-11-07

## 1. Summary
DownloadForge now downloads native HLS and DASH (no FFmpeg subprocess for HLS), FTP and FTPS, through HTTP, HTTPS and SOCKS5 proxies, with Basic, Digest and NTLMv2 logins answered from the Site Manager. Site Manager and proxy passwords live in the OS keyring, not SQLite. Pages that only yt-dlp understands can be resolved; the engine downloads the bytes, and expired media URLs are resolved again without losing progress. MP3/M4A choices are really converted, subtitles arrive as SRT, site adapters are health-checked, and magnet/.torrent downloads exist behind the off-by-default `torrent` feature.

Antigravity committed P7-1 and P7-2 and stopped mid-P7-3 (quota). Claude Code continued at the user's request; its review of the two Antigravity commits found 9 defects, fixed in `2f0a21d` and `2f332de` (§5).

## 2. Task status
| Task | Status | Commit | Proving test(s) | Notes |
|---|---|---|---|---|
| P7-1 HLS | ✅ | `42c7949`, fixes `2f0a21d` `2f332de` | `download-hls/tests/hls_suite.rs` (plain, AES-128, byte ranges + EXT-X-MAP), `ffi/tests/hls_ffi.rs`, `ffi/tests/streams_restart.rs::hls_resumes_after_a_restart_without_refetching_finished_segments` | FFmpeg subprocess path removed from `MainWindow`; FFmpeg only remuxes. Live HLS recording not tested (§7). |
| P7-2 DASH | ✅ | `04ad134`, fixes `2f332de` | `download-dash/tests/dash_suite.rs`, `download-dash` parser `review_tests` (4), `ffi/tests/dash_ffi.rs`, `streams_restart.rs::dash_resumes_…` | Was truncating every SegmentTemplate@duration stream to 10 segments (§5). |
| P7-3 FTP/FTPS | ✅ | `04ed098` | `download-ftp/tests/ftp_suite.rs` (13), `ffi/tests/ftp_ffi.rs` (7) | In-house Tokio client (user decision); suppaftp removed. |
| P7-4 Proxy | ✅ | `ef9ce07` | `download-http/tests/proxy.rs` (5), `ftp_suite.rs::ftp_goes_through_socks5_…`, `ffi/tests/proxy_ffi.rs`, QtTest `optionsProxyTabRoundTrip` | System proxy = environment variables. FTP uses SOCKS5 only. |
| P7-5 Auth + keyring | ✅ | `5af49e2`, `8b37a55` | `download-http` `auth::tests` (RFC 7616 + MS-NLMP vectors), `download-http/tests/auth.rs` (6), `ffi/tests/secrets_ffi.rs` (4), `download-storage` `secrets::tests` (+2 ignored real-keyring tests, run once here) | Keyring: keyring-core + Secret Service store (user decision). |
| P7-6 yt-dlp | ✅ | `fcf99c8` | `download-ytdlp/tests/resolver.rs` (5), `ffi/tests/ytdlp_ffi.rs` (7), QtTest `addDialogOffersYtdlpOnlyWhenInstalled` | Fake yt-dlp script + recorded, redacted JSON; no internet. |
| P7-7 Conversion + subtitles | ✅ | `7b026cb` | `download-core` `convert::tests` (real ffmpeg media), `ffi/tests/conversion_ffi.rs` (4), bridge `test_bridge_forwards_the_chosen_output_format`, QtTest `submitDownloadConvertsToTheChosenFormat`, extension `caption tracks are offered as subtitle downloads` | Fixes a Phase 6 gap: MP3/M4A choices saved the raw stream under an .mp3/.m4a name. |
| P7-8 Adapter registry | ✅ | `7e8f7cb` | `extension/registry.test.cjs` (5), manifests order test | Instagram registered; YouTube logic is not an adapter yet (§6). |
| P7-9 Refresh expired streams | 🟡 | `fcf99c8` | `ytdlp_ffi.rs::expired_media_urls_are_resolved_again_and_the_download_continues`, `…quitting_while_resolving…` | Real caller: yt-dlp re-resolve refreshes tracks in place. **SABR** (YouTube's own protocol) refresh from the browser is not done (§6). |
| P7-10 Torrents (optional) | ✅ | `8792059` | `ffi/tests/torrent_ffi.rs` (`--features torrent`, offline) | Off by default (user decision). |
| Exit gate: regex DASH in Instagram adapter removed | 🔴 | – | – | Not done; needs the bridge to carry the inline MPD (protocol v2). See §6. |

## 3. Verification (paste real output, trimmed)
All run on the final tree (everything committed except the screenshot changes being added):

| Check | Result | Baseline at main 45c5f18 |
|---|---|---|
| `cargo fmt --all -- --check` | clean | clean |
| `cargo clippy --workspace --all-targets -- -D warnings` | clean | clean |
| `cargo clippy -p download-ffi --all-targets --features torrent -- -D warnings` | clean | – |
| `cargo test --workspace` | **263 passed, 0 failed, 4 ignored** (2 large/crash tests + 2 real-keyring tests) | 180 / 0 / 2 |
| `cargo test -p download-ffi --features torrent --test torrent_ffi` | 1 passed (offline) | – |
| `cargo test --release -p download-core --test crash_recovery -- --ignored` | 50/50 (111.31 s) | 50/50 |
| `cd extension && npm test` | **65 passed** | 58 |
| `ctest --test-dir desktop/build` | `c_abi` passed; `desktop_units` **43 of 44 QtTest results**: the only failure is the timing test `eventLoopStaysResponsiveWithTenDownloads` (stalled 33 ms > 16 ms), which also fails on `main` (§6) | 2/2, 40 |
| `grep -rnE "/run/media\|/tmp/downloadforge\|/home/mern-developer" crates desktop/src include` | nothing | nothing |

```text
263 passed 0 failed 4 ignored
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 111.31s   (crash gate)
# tests 65  # pass 65  # fail 0
Totals: 43 passed, 1 failed, 0 skipped, 0 blacklisted   (FAIL: eventLoopStaysResponsiveWithTenDownloads, 33 ms)
```

## 4. Manual checks
- Screenshots from `desktop/build/capture_screenshots docs/reviews/media` (real widgets, sandbox folders):
  - `p7_options_proxy.png`: Options › Proxy in manual SOCKS5 mode, with the password field and bypass list.
  - `p7_add_url_ftp.png`: Add URL with an `ftp://` link (FTP status line) and the yt-dlp option (disabled: not installed here).
  - The capture tool now gives the sandbox its own Downloads folder (`user-dirs.dirs`). Before, the dialogs showed the real home folder and user name, and the re-captured Phase 4 screenshots no longer contain it.
- Real keyring: the two ignored keyring tests were run once on this machine (GNOME Keyring, `login` collection) and pass; afterwards the keyring has no `DownloadForge` entries (checked with `org.freedesktop.Secret.Service.SearchItems`).
- Torrent build: `cargo test -p download-ffi --features torrent --test torrent_ffi` passes offline.

## 5. Design decisions taken
- **Decisions by the user (asked as they came up):**
  - FTP is an in-house Tokio client: suppaftp's async API runs on async-std and its TLS pulls in aws-lc.
  - SOCKS5 approved; it turned out to be built into reqwest 0.12.28 (`socks` feature), so there is no new crate.
  - Keyring 4.2 + Secret Service. The listed keyring 3.6 `linux-native` uses the kernel keyring, which is wiped at logout. The wrapper crate forces every platform store, so its two underlying crates (`keyring-core`, `zbus-secret-service-keyring-store`) are used directly.
  - md-5 + md4 for Digest/NTLM.
  - librqbit behind a feature flag.
- **New crates** (all user-approved):
  - Antigravity added m3u8-rs, aes, cbc and quick-xml.
  - keyring-core, zbus-secret-service-keyring-store and secret-service, plus their crypto generation: aes/cbc/sha2 0.11, hkdf, hmac 0.13, num-*. They reuse our zbus 5.19.
  - md-5 and md4.
  - Optional (`torrent` feature only): librqbit with 183 lockfile entries, including axum, a second reqwest, and aws-lc (C, cmake).
- **Fixes to Antigravity's P7-1/P7-2 commits** (each now has a test):
  1. the desktop did not compile (`m_streamJobs` left behind);
  2. the v3 migration rebuilt `downloads` outside a transaction (data loss on interruption);
  3. HLS/DASH partial state lived in `/tmp`, so it was gone after a reboot;
  4. finished HLS/DASH/FTP jobs were downloaded again after a restart (A5.13);
  5. **DASH SegmentTemplate@duration streams were cut to 10 segments and reported complete**;
  6. `$Number%05d$` panicked;
  7. DASH never emitted a Complete event, so the window kept "downloading";
  8. DASH ignored a failed final rename, recording "complete" for a missing file;
  9. HLS/DASH progress stayed at 0 bytes, and segment files were not written atomically.
- **Also fixed on the way:**
  - The Phase 6 bridge registration missed freshly loaded unpacked extensions ("Access to the specified native messaging host is forbidden").
  - The Site Manager passed a dangling pointer for custom headers.
  - HTTP downloads never received Site Manager logins (Basic auth had no caller); the engine now answers 401s from the Site Manager.
- **Security choices:**
  - No login is sent before a server's 401.
  - With `public_only`, every resolved address must be public, including through a proxy (the target is resolved locally first) and for FTP (PASV addresses ignored) and yt-dlp output.
  - FTPS never falls back to plain text.
  - The torrent session never listens and stops sharing when complete.
  - Tests use `DOWNLOADFORGE_SECRET_STORE=memory` (`.cargo/config.toml`, QtTest, ABI test, screenshot tool).
- **Persistence:**
  - Two new tables, created with `IF NOT EXISTS`, so no version bump: `resolved_sources` (page of a yt-dlp job) and `post_conversions`.
  - Torrent jobs are stored as `plain` records with a `magnet:` URL or a local `.torrent` path, avoiding another table rebuild.
- ABI is v9 (bumped once, by Antigravity); all new functions are in `include/downloadforge.h` and `tests/test_c_abi.cpp`.

## 6. Found, not fixed (out of scope)
- `extension/siteAdapters/instagram.js`, `extension/instagram-page.js`: Instagram's inline DASH manifest is still parsed with regexes (exit gate item). The DASH crate takes an MPD URL. Doing this needs the bridge to carry the manifest text (`protocolVersion` 2 on both sides) and a `df_download_add_dash_manifest`. Suggested: start of Phase 8.
- P7-9 SABR: a YouTube SABR session cannot be refreshed from the browser yet; only yt-dlp-resolved jobs refresh.
- `run_adaptive` emits COMPLETE with no `final_path` (`crates/download-ffi/src/lib.rs`, adaptive mux branch), so the Complete dialog has no path for video+audio jobs. Small; Phase 8.
- A conversion still pending when the app quits during ffmpeg is not re-run after the restart (the job is already complete). Phase 11.
- The File Info dialog path of a browser click does not carry the MP3/M4A/SRT choice (direct path does). Phase 8.
- `eventLoopStaysResponsiveWithTenDownloads` (QtTest) is flaky on this machine: about 1 in 4 runs exceeds 16 ms. **It fails on `main` too** (5 of 15 runs measured in a clean worktree), so it is not a Phase 7 regression. Phase 11 (performance).
- YouTube extraction is not a registered site adapter yet (only Instagram is).
- `crates/download-sabr/src/stream.rs:93` (pre-existing, Phase 3): SABR keeps its parts in `std::env::temp_dir()/downloadforge/parts`, so they are lost at reboot (the HLS/DASH copies of this were fixed). Phase 8.

## 7. Risks / known limitations
- **Public-only playlist with a loopback segment:** the exit gate's test cannot be built offline, because every local server is loopback, so the playlist itself is refused first. What *is* proven:
  - every HLS/DASH/key/init URL goes through `check_public` (4 HLS sites, 3 DASH sites);
  - `check_public` is tested, including through a proxy;
  - the real case (a browser page whose resolved media URL is local) is refused: `ytdlp_ffi.rs::a_browser_page_cannot_resolve_to_a_local_address`.
- **Through a proxy**, a public-only *redirect* to a private host *name* is not caught (literal IPs are), because reqwest follows redirects inside the proxy connection.
- **NTLM** is tested against our own mock (verified with the MS-NLMP vectors), not against IIS.
- **Live HLS** recording is not tested.
- **Without a running Secret Service** (headless), saving a password is refused by design. Old plain-text passwords stay in the database until a keyring is available.
- **Mutation checks:** 26 run (each fix reverted, the restored file touched so cargo/make rebuild, the proving test run), 25 caught: FTP (PASV address, public-only resolution, finished-job guard, saved state, MDTM change), proxy (settings applied, FTP via SOCKS5, bypass), keyring (secure_delete, migration, save path), auth (provider, NTLM single connection, nothing before the challenge, Digest up front), resolver (re-resolve, refresh in place, public_only, restore), HLS/DASH (segment count, Complete event, progress), conversion (Complete held), bridge format, registry. The miss is "HLS refetches finished segments" (K4): with one connection only one or two segments can be in flight, so the bound is not tight enough to tell. The atomic write it relies on is what matters for correctness.

## 8. Questions for the user / reviewer
- Should the Instagram inline-DASH work (protocol v2) go first in Phase 8, before new features?
- The `torrent` feature is off by default. Should release packages (Phase 12) enable it?
