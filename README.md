# DownloadForge

An original download manager in the spirit of IDM, for Linux, Windows and Android, with a browser extension for Chrome, Edge, Brave and Firefox.

- **Engine (Rust, Tokio):** dynamic segmentation (up to 32 connections that re-split while running), resume after pause, restart or crash, SHA-256-checked integrity tests, speed limits, queues and schedules, HTTP/1.1, HTTP/2, FTP/FTPS, HLS and DASH, site logins in the system keyring.
- **Desktop (C++/Qt 6):** the main window with categories, a row per download with its connection bars, every IDM dialog (Add URL, progress, complete, scheduler, batch, site grabber, link picker, options), tray and notifications.
- **Browser extension (MV3):** takes over downloads by file type, a "Download this video" button with the quality list, "Download all links", and a native-messaging bridge to the desktop app.
- **Android (Kotlin, Compose):** the same engine through UniFFI, share-to-download, video sites through the bundled yt-dlp, a notification with Pause all, home-screen widgets and a tablet layout.

Every screen follows one design system: `design/tokens.json` is the only place a colour is defined, and `design/generate-tokens.py` writes the desktop, extension and Android themes from it. Dark, Light and System are available everywhere.

## Coding agents and new machines

Open this folder as the project root. [AGENTS.md](AGENTS.md) links to all 33 bundled skills.
Run `python3 scripts/setup-project-skills.py` on Linux or `py -3 scripts/setup-project-skills.py` on Windows to check the files offline.
The [setup guide](docs/agent-setup.md) covers Graphify, build dependencies and verification.

## Screenshots

| Desktop, Dark | Desktop, Light |
|---|---|
| ![Main window, dark](docs/reviews/media/phase13/p4_mainwindow_dark.png) | ![Main window, light](docs/reviews/media/phase13/p4_mainwindow_light.png) |
| ![Download progress, dark](docs/reviews/media/phase13/p4_progress_dialog_dark.png) | ![Empty main window, light](docs/reviews/media/phase13/p13_empty_state_light.png) |

| Android: Downloads | Detail | Queues | Settings |
|---|---|---|---|
| ![Downloads](docs/reviews/media/phase13/android/downloads_dark.png) | ![Download detail](docs/reviews/media/phase13/android/detail_dark.png) | ![Queues](docs/reviews/media/phase13/android/queues_dark.png) | ![Settings](docs/reviews/media/phase13/android/settings_light.png) |

The desktop screenshots come from the real main window (`desktop/build/capture_screenshots`); the Android ones from the app's screens rendered on a phone by `ScreensTest.capturesTheScreensForTheDocs` with sample data. More in [docs/reviews/media/phase13/](docs/reviews/media/phase13/).

## Build and test

From this folder:

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
(cd extension && npm test)
cmake -S desktop -B desktop/build && cmake --build desktop/build -j"$(nproc)" && ctest --test-dir desktop/build
(cd android && ./gradlew --no-watch-fs testDebugUnitTest)
```

Packages (.deb, Windows installer, APKs) are built by `.github/workflows/packages.yml`; see [docs/RELEASING.md](docs/RELEASING.md).

## Documents

- [PROJECT_STATUS_AND_ROADMAP.md](PROJECT_STATUS_AND_ROADMAP.md): verified status and test numbers
- [docs/reviews/](docs/reviews/): one report per phase
- [GRAPHICS_PIPELINE.md](GRAPHICS_PIPELINE.md): how the logo, icons and themes are generated
- [NOTICES.md](NOTICES.md): third-party licences · [PRIVACY.md](PRIVACY.md)
