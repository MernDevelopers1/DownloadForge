# Third-Party Notices and Open Source Licenses

DownloadForge incorporates open-source libraries and utilities. This document lists the licenses and source offers for bundled and linked third-party software.

---

## 1. GNU General Public License v3.0 (GPL-3.0) Components

### FFmpeg / youtubedl-android:ffmpeg
- **Component:** FFmpeg (`libffmpeg.so`, `ffmpeg` multimedia multiplexer)
- **License:** GNU General Public License version 3.0 (GPL-3.0)
- **Android Integration:** `io.github.junkfood02.youtubedl-android:ffmpeg:0.18.1`
- **Source Code Offer:**
  In accordance with Section 6 of the GNU General Public License v3.0, the complete corresponding machine-readable source code for the bundled FFmpeg binaries, build scripts, and modifications is available from:
  - Upstream FFmpeg: [https://ffmpeg.org/download.html](https://ffmpeg.org/download.html)
  - youtubedl-android FFmpeg repository: [https://github.com/junkfood02/youtubedl-android](https://github.com/junkfood02/youtubedl-android)
  - You may also request a copy of the source code corresponding to any binary distribution of DownloadForge by contacting `dev@downloadforge.internal` or opening an issue on GitHub.
- **Notice:** The Android release APK including this FFmpeg library is distributed under the terms of the GNU General Public License version 3.0 (GPL-3.0).

---

## 2. The Unlicense / Public Domain Components

### yt-dlp / youtubedl-android
- **Component:** yt-dlp and Python runtime assets
- **License:** The Unlicense / Public Domain
- **Source Code:** [https://github.com/yt-dlp/yt-dlp](https://github.com/yt-dlp/yt-dlp)

---

## 3. Mozilla Public License 2.0 (MPL-2.0) Components

### Mozilla UniFFI
- **Component:** UniFFI Kotlin runtime and bindings
- **License:** Mozilla Public License 2.0 (MPL-2.0)
- **Source Code:** [https://github.com/mozilla/uniffi-rs](https://github.com/mozilla/uniffi-rs)

---

## 4. LGPL / GPL Components

### The Qt Company (Qt6)
- **Component:** Qt6 Core, Gui, Widgets, Network, Multimedia
- **License:** GNU Lesser General Public License version 3.0 (LGPL-3.0) / GPL-3.0
- **Source Code:** [https://www.qt.io/download-open-source](https://www.qt.io/download-open-source)

---

## 5. Permissive Open Source Libraries (MIT, Apache-2.0, BSD)

DownloadForge uses standard Rust crates and C/C++ libraries licensed under permissive open source terms:
- **Tokio:** MIT License ([https://github.com/tokio-rs/tokio](https://github.com/tokio-rs/tokio))
- **Reqwest:** MIT / Apache-2.0 ([https://github.com/seanmonstar/reqwest](https://github.com/seanmonstar/reqwest))
- **Rusqlite / SQLite:** MIT License / Public Domain
- **Zbus / Secret Service:** MIT License
- **Ring / Rustls:** ISC / OpenSSL / Apache-2.0 / MIT
- **Java Native Access (JNA):** Apache-2.0 / LGPL-2.1
- **AndroidX Jetpack & Jetpack Compose:** Apache-2.0
- **Google Material Design Icons:** Apache-2.0
- **librqbit (BitTorrent engine):** Apache-2.0 ([https://github.com/ikatson/rqbit](https://github.com/ikatson/rqbit))


---

## 6. SIL Open Font License 1.1 (OFL-1.1) Components

Bundled unmodified in the desktop app (`assets/fonts/`, loaded from the Qt resources at start; Phase 13, user decision 2026-11-25). The full licence texts ship next to the fonts. Source Code Pro is also bundled unmodified in the Android app (`android/app/src/main/res/font/source_code_pro.ttf`, for speeds, sizes and links; user decision 2026-11-25); its licence and copyright are in the font's own name table and in this file.

### Google Sans Flex
- **Component:** `GoogleSansFlex.ttf` (variable font, from `google/fonts`: `ofl/googlesansflex/GoogleSansFlex[ROND,opsz,slnt,wdth,wght].ttf`)
- **License:** SIL Open Font License 1.1 (`assets/fonts/GoogleSansFlex-OFL.txt`), Copyright 2015 The Google Sans Flex Authors
- **Source:** [https://github.com/googlefonts/googlesans-flex](https://github.com/googlefonts/googlesans-flex)

### Source Code Pro
- **Component:** `SourceCodePro.ttf` (variable font, from `google/fonts`: `ofl/sourcecodepro/SourceCodePro[wght].ttf`)
- **License:** SIL Open Font License 1.1 (`assets/fonts/SourceCodePro-OFL.txt`), Copyright 2010, 2012 Adobe Systems Incorporated, Reserved Font Name "Source"
- **Source:** [https://github.com/adobe-fonts/source-code-pro](https://github.com/adobe-fonts/source-code-pro)
