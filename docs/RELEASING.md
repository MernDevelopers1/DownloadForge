# Releasing DownloadForge

This document outlines the end-to-end checklist and release workflow for DownloadForge binaries and store assets across Linux, Windows, Android, and WebExtensions.

---

## 0. Packages from GitHub Actions (the normal way, 2026-11-20)

Every push to `main` runs `.github/workflows/packages.yml`, which builds all three packages:

| Job | Runner | Output (artifact) |
|---|---|---|
| `deb` | Ubuntu 24.04 | `downloadforge-linux-deb`: `downloadforge_0.1.0_amd64.deb` (Ubuntu 24.04 or newer) |
| `apk` | Ubuntu 24.04 | `downloadforge-android-apk`: release APKs (signed when the secrets below exist, else `*-release-unsigned.apk`) + debug APKs |
| `exe` | Windows Server 2022 (MSVC, Qt 6.8.3 via `jurplel/install-qt-action`, NSIS) | `downloadforge-windows-exe`: `DownloadForge-Setup-0.1.0-x64.exe` + portable zip |

Download them from the run's page (Actions → Packages → the run → Artifacts). A `v*` tag also
creates a GitHub Release with all files and `SHA256SUMS`. The run can also be started by hand
(Actions → Packages → Run workflow). `ci.yml` keeps running the tests on every push.

One-time setup on GitHub:
1. Repository → Settings → Actions → General: allow actions (including third-party actions
   `dtolnay/rust-toolchain`, `jurplel/install-qt-action`, `softprops/action-gh-release`) and give
   the workflow token "Read and write permissions" (needed for releases on a tag).
2. Optional, for installable release APKs: Settings → Secrets and variables → Actions → add
   `ANDROID_KEYSTORE_BASE64` (`base64 -w0 release.keystore`), `ANDROID_KEYSTORE_PASSWORD`,
   `ANDROID_KEY_ALIAS`, `ANDROID_KEY_PASSWORD`. Keep the keystore itself out of git and use the
   same key for every release.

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
   - **CI signing:** the `apk` job in `.github/workflows/packages.yml` signs the release APKs
     on every run when repository secrets (`ANDROID_KEYSTORE_BASE64`, `ANDROID_KEYSTORE_PASSWORD`,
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

---

## 6. Vercel Next.js Website Auto-Sync (`website/`)

The public download website lives in `website/` and links directly to GitHub Releases without committing installer binaries to Git or Vercel.

1. **Vercel Project Setup (one-time):**
   - Import `MernDevelopers1/DownloadForge` in Vercel.
   - Set **Root Directory** to `website`.
   - Set **Ignored Build Step** to `git diff HEAD^ HEAD --quiet .` so Rust/C++/Android commits do not trigger unnecessary website rebuilds.
   - Add Vercel Environment Variables:
     - `GITHUB_OWNER=MernDevelopers1`
     - `GITHUB_REPO=DownloadForge`
     - `GITHUB_TOKEN` (optional read-only PAT to raise GitHub API quota from 60 to 5,000 req/hr)
     - `VERCEL_REVALIDATE_SECRET` (random 32-byte hex string)
2. **GitHub Actions Secrets (one-time):**
   - `VERCEL_SITE_URL`: your deployed site URL (e.g. `https://downloadforge.vercel.app`)
   - `VERCEL_REVALIDATE_SECRET`: the exact same secret configured in Vercel
3. **Automatic Release Sync:**
   - Pushing `git tag v0.2.0 && git push origin v0.2.0` runs `.github/workflows/packages.yml`, attaches all installers + `SHA256SUMS` + `release-manifest.json` to the GitHub Release, and calls `POST $VERCEL_SITE_URL/api/revalidate` so the website serves the new installers within seconds.


