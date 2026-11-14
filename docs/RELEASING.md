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
   ./packaging/linux/build-deb.sh               # needs the desktop build; Depends: from dpkg-shlibdeps
   ./packaging/linux/build-appimage.sh --portable
   ```
   Outputs:
   - `downloadforge_0.1.0_amd64.deb` (built on Ubuntu 26.04 it needs glibc >= 2.39, i.e. Ubuntu 24.04+)
   - `DownloadForge-0.1.0-linux-x86_64-portable.tar.gz`: a portable bundle **without** the Qt
     libraries, **not** an AppImage. Without `--portable` the script exits 3 unless `appimagetool`
     is installed; a real AppImage (with `linuxdeploy` to bundle Qt) is Phase 12F work.
   - `build-deb.sh` builds from an isolated temporary staging tree, keeping `packaging/linux/debian/DEBIAN/control`
     completely unmutated and clean in version control.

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
   - **Local signing:** Gradle signs the release build when `KEYSTORE_FILE`, `KEYSTORE_PASSWORD`,
     `KEY_ALIAS` and `KEY_PASSWORD` are set, e.g.
     `KEYSTORE_FILE=... KEYSTORE_PASSWORD=... KEY_ALIAS=... KEY_PASSWORD=... ./gradlew assembleRelease`.
     Without them the outputs are `*-release-unsigned.apk`, which Android will not install. Keep
     the keystore out of git and use the **same** key for every release, or users cannot update.
   - **CI signing:** A tag-triggered release job in `.github/workflows/ci.yml` builds and signs
     release APKs when repository secrets (`ANDROID_KEYSTORE_BASE64`, `ANDROID_KEYSTORE_PASSWORD`,
     `ANDROID_KEY_ALIAS`, `ANDROID_KEY_PASSWORD`) are configured.

   **Desktop update feed:** the update checker reads the GitHub Releases API of
   `MernDevelopers1/DownloadForge` over HTTPS and accepts only release pages of that repository.
   The feed is **not signed**; a signature check is Phase 12F work.

2. **Generate SHA256SUMS:**
   ```bash
   cd packaging/dist
   sha256sum * > SHA256SUMS
   ```

---

## 4. GitHub Release Publication

1. Publish a new GitHub Release with tag `v<version>` (e.g. `v0.1.0`).
2. Attach the generated `.deb`, `.tar.gz` (portable bundle), `.exe`, `.zip`, the **signed** `.apk`, and `SHA256SUMS`.
3. Include links to `NOTICES.md` for GPL-3.0 FFmpeg source code offers and `PRIVACY.md`.

---

## 5. WebExtension Store Listings

Pre-formatted store listing descriptions, category tags, permissions justifications, and privacy links:
- **Chrome Web Store:** [`docs/store-listings/chrome-web-store.md`](file:///run/media/mern-developer/7027e68a-3cba-440a-959e-c945759fc2a7/Projects/IDM%20CLONE%20IN%20NATIVE/downloadforge/docs/store-listings/chrome-web-store.md)
- **Firefox Add-ons (AMO):** [`docs/store-listings/firefox-amo.md`](file:///run/media/mern-developer/7027e68a-3cba-440a-959e-c945759fc2a7/Projects/IDM%20CLONE%20IN%20NATIVE/downloadforge/docs/store-listings/firefox-amo.md)
- **Microsoft Edge Add-ons:** [`docs/store-listings/edge-addons.md`](file:///run/media/mern-developer/7027e68a-3cba-440a-959e-c945759fc2a7/Projects/IDM%20CLONE%20IN%20NATIVE/downloadforge/docs/store-listings/edge-addons.md)


