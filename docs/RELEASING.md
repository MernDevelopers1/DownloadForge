# Releasing DownloadForge

This document outlines the end-to-end checklist and release workflow for DownloadForge binaries and store assets across Linux, Windows, Android, and WebExtensions.

---

## 1. Pre-Flight Verification

Before creating a release tag or building distribution artifacts:

1. **Verify Workspace Baselines:**
   ```bash
   cargo fmt --all -- --check
   cargo clippy --workspace --all-targets -- -D warnings
   cargo test --workspace
   cargo test -p download-ffi --features torrent --test torrent_ffi
   (cd extension && npm test)
   (cd desktop/build && ctest --output-on-failure)
   (cd android && ./gradlew testDebugUnitTest)
   ```

2. **Security & Licensing Gates:**
   ```bash
   cargo deny check
   cargo audit --ignore RUSTSEC-2026-0459 --ignore RUSTSEC-2026-0194 --ignore RUSTSEC-2026-0195 --ignore RUSTSEC-2026-0293
   ```

3. **Check Contracts:**
   - Verify `DF_ABI_VERSION` is in sync between `include/downloadforge.h` and `crates/download-ffi/src/lib.rs`.
   - Verify no hard-coded developer paths remain:
     ```bash
     grep -rnE "/run/media|/tmp/downloadforge|/home/mern-developer" crates desktop/src include
     ```

---

## 2. Packaging Build Artifacts

Execute packaging scripts to produce release assets in `packaging/dist/`:

1. **Linux Packages:**
   ```bash
   ./packaging/linux/build-deb.sh
   ./packaging/linux/build-appimage.sh
   ```
   Outputs:
   - `downloadforge_0.1.0_amd64.deb`
   - `DownloadForge-0.1.0-linux-x86_64-portable.tar.gz` (or `.AppImage`)

2. **Windows Packages:**
   ```bash
   ./packaging/windows/build-portable-zip.sh
   # On Windows / CI with makensis:
   makensis packaging/windows/installer.nsi
   ```
   Outputs:
   - `DownloadForge-0.1.0-windows-x64-portable.zip`
   - `DownloadForge-Setup-0.1.0-x64.exe`

3. **Android APKs:**
   ```bash
   # Release build (splits arm64-v8a and x86_64):
   ./packaging/android/build-apk.sh --release
   ```
   Outputs:
   - `android/app/build/outputs/apk/release/app-arm64-v8a-release-unsigned.apk`
   - `android/app/build/outputs/apk/release/app-x86_64-release-unsigned.apk`

4. **WebExtension Packages:**
   ```bash
   node extension/build.mjs
   ```
   Outputs:
   - `extension/dist/downloadforge-chrome.zip`
   - `extension/dist/downloadforge-edge.zip`
   - `extension/dist/downloadforge-firefox.zip`

---

## 3. Signing and Integrity

1. **Android Signing:**
   Release APKs in CI are signed using `apksigner` with private release keystores provided via repository secrets (`ANDROID_RELEASE_KEYSTORE`, `KEYSTORE_PASSWORD`, `KEY_ALIAS`, `KEY_PASSWORD`). Never commit release keystores.

2. **Generate SHA256SUMS:**
   ```bash
   cd packaging/dist
   sha256sum * > SHA256SUMS
   ```

---

## 4. GitHub Release Publication

1. Publish a new GitHub Release with tag `v<version>` (e.g. `v0.1.0`).
2. Attach the generated `.deb`, `.tar.gz`, `.AppImage`, `.exe`, `.zip`, `.apk`, and `SHA256SUMS`.
3. Include links to `NOTICES.md` for GPL-3.0 FFmpeg source code offers and `PRIVACY.md`.

