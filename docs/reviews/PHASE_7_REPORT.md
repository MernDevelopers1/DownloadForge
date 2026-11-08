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

---

## 9. Reviewer findings (independent review, Claude Code, 2026-11-08)

A fresh session reviewed the branch as delivered (head `beb2e05`). It ran the §3 verification, read `git diff main...phase-7-protocols` (98 files, +16.4k lines), and traced each feature's real path. Three sub-reviews (HLS/DASH, FTP, auth/proxy/secrets/yt-dlp) were run in parallel. Each of their findings was re-checked against the code before it was accepted; one was rejected (FTP percent-decoding has no off-by-one).

**Baseline as delivered:** green and as claimed. 263/0/4, torrent 1/1, crash 50/50, extension 65, ctest 2/2 (44/44 QtTest on that run), fmt, clippy and the path grep all clean. Dependencies match the approved list: rustls, tokio-rustls, webpki-roots and digest were already in the tree through reqwest, and hmac 0.13 came with the approved keyring crypto.

### 9.1 Defects fixed (each with a test that fails without the fix)

| # | Severity | Defect | Fix | Proving test |
|---|---|---|---|---|
| R1 | 🔴 integrity | **HLS AES-128 without an IV attribute decrypted every segment after the first with the first segment's IV.** m3u8-rs attaches the key only to the segment after `#EXT-X-KEY`. CBC with a wrong IV garbles only the first block, so the padding still checked out and the job "completed" with a corrupt TS header in every segment. The mock always sent an explicit IV. | IV per segment: the explicit IV, else that segment's media sequence number (RFC 8216 §5.2). Unsupported methods (SAMPLE-AES) are refused, not saved still encrypted. | `hls_suite::aes_128_without_iv_uses_each_segments_media_sequence_number` |
| R2 | 🔴 privacy | **HLS and DASH ignored the configured proxy.** Each built its own `HttpClient::new()` (environment proxy only). A user with a SOCKS proxy leaked their address on every stream, and `check_public` ran against the wrong proxy config. | `execute_with(&HttpClient)`; the engine passes its shared client. | `hls_suite::execute_with_uses_the_given_client_and_its_proxy`, `streams_restart::hls_goes_through_the_configured_proxy` |
| R3 | 🔴 integrity | **DASH resume appended a second copy of a finished track.** After a track was stitched, its state and segment files were deleted, but the track file stayed. A pause during the audio track (or a failed mux) made the next run download the whole video again and append it. HLS had the same pattern after a crash or failed remux. | The track/raw file is rebuilt from scratch (truncate) at stitch time, and every segment file must exist (a missing one is an error, never skipped). Segment files are deleted only after the file is synced. "Done" means "segment file present", not "listed in the state file". | `dash_suite::a_track_left_by_an_earlier_run_is_not_appended_to`, `hls_suite::a_stale_raw_file_from_an_earlier_run_is_not_appended_to` |
| R4 | 🔴 data loss | **DASH overwrote an existing file with the output's name**, by rename or by ffmpeg `-y`. | `resolve_unique_path`, chosen just before the mux. | `dash_suite::an_existing_file_is_never_overwritten` |
| R5 | 🔴 integrity | **DASH `BaseURL` ignored for templates and SegmentLists.** Only the Representation/AdaptationSet BaseURL was used, and only for single files. `<BaseURL>https://cdn/v1/</BaseURL>` + `media="seg-$Number$.m4s"` (a very common layout) fetched from the MPD's host. | The full chain MPD > Period > AdaptationSet > Representation is applied to template, SegmentList and init URLs. | parser `base_urls_chain_through_every_level` |
| R6 | 🔴 integrity | **DASH `<S r="-1">` gave one segment.** This is the same silent truncation as the 10-segment bug, reported complete. | Repeat to the next `S@t`, or to the end of the period. | parser `open_ended_timeline_repeats_to_the_end` |
| R7 | 🟠 integrity | **DASH SegmentBase files had their init bytes written twice** (an init range of the file, then the whole file). | A single-file Representation is fetched once, with no separate init. | parser `segment_base_files_are_not_prefixed_with_their_init_again` |
| R8 | 🟠 integrity | **Multi-period MPDs were silently cut to one period**, and text/subtitle AdaptationSets were muxed as audio. A Representation's partial SegmentTemplate replaced the AdaptationSet's instead of inheriting from it (zero segments, "complete"). | Multi-period is refused with a clear error. Text sets are skipped. Templates are merged. A track with no segments is an error. | parser `multi_period_is_refused_and_text_tracks_are_not_audio`, `representation_templates_inherit_from_the_adaptation_set` |
| R9 | 🟠 integrity | **HLS/DASH relative URIs resolved against the pre-redirect URL.** **A byte-range request answered with 200 (whole resource) was written as the segment.** `EXT-X-BYTERANGE:0` underflowed. | Resolve against `resp.url()`. A ranged request must get 206. A zero length is refused. | `hls_suite::relative_uris_resolve_against_the_redirected_playlist_url`, `…a_byte_range_answered_with_the_whole_file_is_refused` |
| R10 | 🔴 security | **Site Manager `*.example.com` matched `evilexample.com`** (plain `ends_with`, case-sensitive). Phase 7 wired this matcher into automatic 401 answers, so any host whose name ends in the suffix could ask for the password (Basic) or an NTLMv2 response. | Domain-boundary match (`host == suffix` or `.suffix`), case-insensitive, trailing dot ignored. | storage `site_cred…` test (new asserts) |
| R11 | 🟠 security | **A browser page given to yt-dlp was never checked against `public_only`.** yt-dlp fetches the page itself, so a browser "page" on `127.0.0.1`/LAN was fetched. **yt-dlp read `yt-dlp.conf`** from its directory and the working directory (`--exec` etc.). **The page's cookies went to media on any host** yt-dlp named. | Page `check_public` before yt-dlp runs (POLICY_BLOCKED). `--ignore-config`. Cookies only to media on the page's host. | `ytdlp_ffi::a_local_browser_page_is_not_given_to_ytdlp`, `resolver::…` (asserts `--ignore-config`), ffi unit `page_cookies_stay_with_the_page_host` |
| R12 | 🟠 functional | **Every browser download failed with a proxy configured by name** (`localhost:9050`, `proxy.corp`): the public-only resolver also resolved the proxy's own host and refused it. **The bypass list ignored `*.example.com` and spaces**, which the UI advertises. | The resolver lets the configured proxy host through (destinations behind a proxy are still checked by `check_public`). The bypass list is normalised to reqwest's syntax. | http unit `the_proxy_host_itself_resolves_through_the_public_only_resolver`, `bypass_lists_accept_wildcards_and_spaces` |
| R13 | 🟠 availability | **FTPS TLS handshakes had no timeout, and `RETR` was not cancellable.** A server that accepts TCP and never answers the ClientHello hung the job forever, and Pause did nothing. **Control reply lines were unbounded** (memory growth for 30 s). | Handshakes bounded by the session timeout. `RETR` inside the cancel `select!`. Reply lines capped at 8 KiB. | `ftp_suite::a_stalled_tls_handshake_times_out`, `…an_endless_reply_line_is_refused` |
| R14 | 🟡 UI | **Finished DASH/FTP/torrent jobs listed 0 downloaded bytes** after a restart (`df_download_list` only special-cased HLS/SABR). | A complete job lists all its bytes, whatever its kind. | `dash_ffi::test_ffi_dash_…` (new asserts) |
| R15 | 🟡 disk | **Deleting an HLS/DASH/SABR job left its segment files** in the parts directory for good. | `<id>.*` files removed on delete (UUID prefix). | `streams_restart::deleting_a_stream_job_removes_its_partial_files` |
| R16 | 🟡 UI (known item) | **Adaptive COMPLETE had no `final_path`**, and was emitted before the record was marked complete. | Record first, then the event with the muxed path and name. | `ffi_lifecycle::test_adaptive_persistence_recovery_and_mux` (new asserts) |
| R17 | 🟡 (known item) | **The File Info dialog dropped the browser's MP3/M4A/SRT choice.** | The format travels to the dialog's accept. New read-only `df_download_get_conversion` (additive, within the unreleased ABI v9) makes it observable. | QtTest `fileInfoDialogKeepsTheBrowsersOutputFormat`, ABI test |
| R18 | 🟡 (known item) | **SABR parts lived in `/tmp`** (often a RAM disk; never cleaned). | The engine's parts directory. | none: SABR has no offline fixture (see 9.3) |
| R19 | 🟡 test (known item) | **`eventLoopStaysResponsiveWithTenDownloads` flaked** (one gap over 16 ms, also on `main`). | Judges the 99th-percentile gap (≤ 16 ms) and caps the worst gap at 100 ms, which a blocking UI-thread call still exceeds. | itself |

### 9.2 Decisions on the open items
- **Instagram inline DASH (exit gate 🔴): deferred to Phase 8 as P8-0, first task.** It needs the bridge to carry the MPD text (`protocolVersion` 2 on both sides), `df_download_add_dash_manifest`, and storage of the manifest so it survives a restart. The DASH crate is now correct enough to take it (R5–R8). Phase 7 is merged with this gate explicitly open.
- **SABR refresh from the browser (P7-9 🟡): deferred to Phase 8 (P8-0b).** yt-dlp jobs refresh; SABR does not.
- Adaptive `final_path`, the File Info format, SABR parts in `/tmp` and the flaky QtTest: fixed (R16–R19).

### 9.3 Found, not fixed (moved to Phase 8 unless noted)
- FTP: a server's per-IP connection limit (`421`) fails the job instead of using fewer connections. FTPS data channels may not reuse the control session's TLS session (vsftpd `require_ssl_reuse`). Only an unknown-size FTPS EOF without `close_notify` fails. URL-embedded FTP passwords are stored in the record URL and the `.ftp.json` state.
- HTTP auth: Basic is sent over plain `http://` in answer to any 401 (injectable). After a redirect, a 401 is answered with the *original* host's login and Digest state (no leak to the new host; reqwest strips the header). Digest nonce count is shared across segments.
- Proxy: a public-only *redirect* to a private host name through a proxy is not caught (known §7 risk, now documented in more detail). A malformed proxy host (`http://proxy:8080` typed into the field) silently becomes `placeholder`. yt-dlp is not given `--proxy`.
- Keyring calls (`df_site_credential_*`, `df_setting_set` with a manual proxy) run on the calling (UI) thread and can block on a locked keyring (A5.4). The migration's WAL checkpoint result is ignored.
- HLS: live playlists are downloaded as a snapshot. Multiple `EXT-X-MAP`s and separate `EXT-X-MEDIA` audio renditions are not handled. HLS/DASH have no per-segment retry.
- SABR has no offline end-to-end test (R18 is untested).

## 10. Reviewer verification (final tree, 2026-11-08)

| Check | Result | As delivered |
|---|---|---|
| `cargo fmt --all -- --check` | clean | clean |
| `cargo clippy --workspace --all-targets -- -D warnings` | clean | clean |
| `cargo clippy -p download-ffi --all-targets --features torrent -- -D warnings` | clean | clean |
| `cargo test --workspace` | **283 passed, 0 failed, 4 ignored** | 263 / 0 / 4 |
| `cargo test -p download-ffi --features torrent --test torrent_ffi` | 1 passed (offline) | 1 |
| `cargo test --release -p download-core --test crash_recovery -- --ignored` | 50/50 (115.26 s) | 50/50 |
| `cd extension && npm test` | 65 passed | 65 |
| `ctest --test-dir desktop/build` | 2/2; `desktop_units` **45/45**, three runs in a row (event-loop gap p99 11–12 ms, worst 23–38 ms) | 2/2, 43–44/44 (flaky) |
| path grep (`/run/media`, `/tmp/downloadforge`, `/home/mern-developer`) | nothing | nothing |

**Dependencies:** no new crate. `download-ffi` now uses the workspace `url` crate (already in the tree); `Cargo.lock` gains only that edge.
**ABI:** stays v9 (Phase 7 is not released); one additive function, `df_download_get_conversion`, in the header and the C ABI test.

**Mutation checks (23 run, 23 caught).** For each check, the fix was reverted or its essential line disabled, the proving test was run, and the file was restored and touched (`os.utime`) so cargo and make rebuild. The checks:
- HLS: per-segment IV, redirect base, 206 check, stale raw file, given client;
- DASH: `r=-1`, BaseURL chain, SegmentBase init, multi-period, stale track, unique name;
- wildcard boundary, proxy host resolution;
- FTP: TLS timeout, reply-line cap;
- FFI: list bytes, parts cleanup, HLS through the proxy, yt-dlp page `public_only`, cookie host, adaptive `final_path`;
- `--ignore-config`;
- desktop: File Info format (the QtTest is rebuilt by make).

Untested fixes: R18 (SABR parts directory, no offline SABR fixture) and R19, which is the test itself.
