# Releasing DownloadForge

This document outlines the end-to-end checklist and release workflow for DownloadForge binaries and store assets across Linux, Windows, Android, and WebExtensions.

---

## 0. Prepare the next version

Use Python 3.11 or newer, Git and Rust. Start with clean version files and an up-to-date
local tag list. Run from the repository root. The example assumes v0.2.0 and Android 1.1.0
are the current release.

```sh
git fetch origin --tags
python scripts/release.py check
python scripts/release.py bump --version 0.2.1 --android 1.1.1
python scripts/release.py check --tag v0.2.1
git diff --check
git diff -- Cargo.toml Cargo.lock desktop/CMakeLists.txt extension/manifest.json extension/manifest.firefox.json packaging/windows/installer.nsi android/app/build.gradle.kts
```

The helper increases Android versionCode, updates the workspace, CMake, NSIS and extension
versions, refreshes the lockfile offline and runs the FFI version test. Fetch dependencies
with `cargo fetch --locked` first if needed. It restores the version files on failure.
Review the diff and commit the intended changes. The helper leaves Git history and tags alone.

GitHub Actions builds installers, portable packages, both Android ABIs and browser ZIPs
on main. A version tag requires CI on that exact commit and all package jobs to pass
before publication. Main builds may contain unsigned and debug APKs. Tagged builds require
the four signing secrets below and the existing certificate. Never commit the signing key.

## 1. Pre-Flight Verification

Before creating a release tag or building distribution artifacts:

1. **Verify Workspace Baselines:**
   ```bash
   cargo fmt --all -- --check
   cargo clippy --workspace --all-targets -- -D warnings
   cargo test --locked --workspace
   cargo test -p download-ffi --features torrent --test torrent_ffi
   (cd extension && npm test)
   (cd desktop/build && ctest --output-on-failure)
   node --test tests/android-media.test.cjs
   python3 -m unittest discover -s scripts -p 'test_release*.py'
   npm --prefix website test
   npm --prefix website run typecheck
   npm --prefix website run build
   ./packaging/android/build-apk.sh
   (cd android && ./gradlew testDebugUnitTest lintDebug assembleDebugAndroidTest)
   ```

2. **Security & Licensing Gates:**
   ```bash
   cargo deny check
   cargo audit --ignore RUSTSEC-2026-0293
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
   - `downloadforge_0.2.0_amd64.deb` (built on Ubuntu 24.04 it needs glibc >= 2.39, i.e. Ubuntu 24.04+)
   - `DownloadForge-0.2.0-linux-x86_64-portable.tar.gz`: a portable bundle **without** the Qt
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
   - `DownloadForge-0.2.0-windows-x64-portable.zip`
   - `DownloadForge-Setup-0.2.0-x64.exe`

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
   Review the remaining ringbuf advisory exception in `deny.toml` at every release.
   A checksum verifies integrity. It does not authenticate the update feed.

2. **Local packaging rehearsal**

   Collect the expected nine production files from the package jobs into a directory
   named `artifacts`. Run the following for a matching version using a fresh output directory.
   The APK signing check runs separately on the build runner before artifact upload.

   ```sh
   python3 scripts/release.py prepare --source artifacts --dist release-dist --tag v0.2.1
   (cd release-dist && sha256sum --check --strict SHA256SUMS)
   ```

## 4. Publish and verify

Push the reviewed branch and wait for CI and Packages on that commit. After approval,
tag that exact commit. Use an unused version and confirm the branch and remote first.

```sh
git push origin main
git fetch origin main
git rev-parse HEAD origin/main
# Continue only when both hashes match the reviewed green commit.
git tag -a v0.2.1 -m "DownloadForge 0.2.1"
git push origin v0.2.1
# After the release job completes
python scripts/release.py site --tag v0.2.1
```

The tag workflow publishes nine production packages, `release-manifest.json` and
`SHA256SUMS`. It generates notes from the previous stable tag and checks all ten
public redirects after revalidation. Check the release page, Android signing identity,
[notices](../NOTICES.md), [privacy policy](../PRIVACY.md) and upgrade behavior before announcing.

### Recovery

- If a check fails before publication, inspect the failing step. Retry transient runner
  failures on the same commit. Ship source changes under a fresh version.
- If a digest differs, stop distribution and check the artifact against the trusted build.
  Never replace a published asset or move a public tag in place.
- If a release breaks upgrades, mark it as a prerelease and restore the last verified
  stable release as latest. Refresh the website cache and verify its previous redirects
  using the corresponding checkout. For a website-only regression, roll Vercel back to
  the last working deployment.
- Revert or fix the regression on main, keep the Android signing key and use a higher
  versionCode than every shipped build. Verify the corrected upgrade with existing data
  and publish a new patch. Avoid uninstalling the Android app during rollback testing.

## 5. WebExtension Store Listings

Pre-formatted store listing descriptions, category tags, permissions justifications, and privacy links:
- **Chrome Web Store:** [`docs/store-listings/chrome-web-store.md`](store-listings/chrome-web-store.md)
- **Firefox Add-ons (AMO):** [`docs/store-listings/firefox-amo.md`](store-listings/firefox-amo.md)
- **Microsoft Edge Add-ons:** [`docs/store-listings/edge-addons.md`](store-listings/edge-addons.md)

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
     - `REVALIDATE_SECRET` (random 32-byte hex string)
2. **GitHub Actions Secrets (one-time):**
   - `VERCEL_SITE_URL`: your deployed site URL (e.g. `https://download-forge.vercel.app`)
   - `REVALIDATE_SECRET` must match the secret configured in Vercel. Both the workflow
     and website also accept `VERCEL_REVALIDATE_SECRET` when `REVALIDATE_SECRET` is unset.
     Keep the same value on both sides. No change is needed for existing legacy setups.
3. **Automatic release sync** runs after GitHub publication. If revalidation fails, check
   the site URL and matching secrets privately. Retry the cache refresh and the read-only
   site check before considering another release.
