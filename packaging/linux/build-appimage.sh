#!/bin/bash
set -euo pipefail

# DownloadForge AppImage Generator
# Mental Model (MERN developer):
# Like bundling an Electron app or Node PKG bundle into a single standalone `.AppImage` executable
# that runs on any Linux distribution without system installation.

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_ROOT="$(cd "${SCRIPT_DIR}/../.." && pwd)"
APP_DIR="${PROJECT_ROOT}/packaging/linux/appimage/AppDir"
DIST_DIR="${PROJECT_ROOT}/packaging/dist"

echo "=========================================================="
echo " Preparing AppImage Bundle Directory"
echo "=========================================================="

# 1. Clean and initialize AppDir structure
rm -rf "${APP_DIR}"
mkdir -p "${APP_DIR}/usr/bin"
mkdir -p "${APP_DIR}/usr/lib"
mkdir -p "${APP_DIR}/usr/share/applications"
mkdir -p "${APP_DIR}/usr/share/icons/hicolor/128x128/apps"

# 2. Stage AppRun entrypoint
if [ -f "${SCRIPT_DIR}/appimage/AppRun" ]; then
    cp "${SCRIPT_DIR}/appimage/AppRun" "${APP_DIR}/AppRun"
elif [ -f "${SCRIPT_DIR}/AppRun" ]; then
    cp "${SCRIPT_DIR}/AppRun" "${APP_DIR}/AppRun"
fi
chmod 755 "${APP_DIR}/AppRun"

# 3. Stage desktop entry and icon at root (AppImage standard)
cp "${PROJECT_ROOT}/packaging/linux/downloadforge.desktop" "${APP_DIR}/downloadforge.desktop"
cp "${PROJECT_ROOT}/packaging/linux/downloadforge.desktop" "${APP_DIR}/usr/share/applications/"

if [ -f "${PROJECT_ROOT}/assets/branding/app-logo.png" ]; then
    cp "${PROJECT_ROOT}/assets/branding/app-logo.png" "${APP_DIR}/downloadforge.png"
    cp "${PROJECT_ROOT}/assets/branding/app-logo.png" "${APP_DIR}/usr/share/icons/hicolor/128x128/apps/downloadforge.png"
fi

# 4. Copy Release Binaries & Libraries
cd "${PROJECT_ROOT}"
cargo build --release -p download-bridge -p download-ffi

cp "${PROJECT_ROOT}/target/release/downloadforge-bridge" "${APP_DIR}/usr/bin/"
cp "${PROJECT_ROOT}/target/release/libdownload_ffi.so" "${APP_DIR}/usr/lib/"
strip --strip-unneeded "${APP_DIR}/usr/bin/downloadforge-bridge" || true
strip --strip-unneeded "${APP_DIR}/usr/lib/libdownload_ffi.so" || true

# If desktop binary is compiled, include it
if [ -f "${PROJECT_ROOT}/desktop/build/downloadforge-desktop" ]; then
    cp "${PROJECT_ROOT}/desktop/build/downloadforge-desktop" "${APP_DIR}/usr/bin/"
    strip --strip-unneeded "${APP_DIR}/usr/bin/downloadforge-desktop" || true
fi

# 5. Check if appimagetool is available; if not, package as a portable .tar.gz bundle
mkdir -p "${DIST_DIR}"
if command -v appimagetool >/dev/null 2>&1; then
    echo "Running appimagetool..."
    appimagetool "${APP_DIR}" "${DIST_DIR}/DownloadForge-x86_64.AppImage"
    echo "Created: ${DIST_DIR}/DownloadForge-x86_64.AppImage"
else
    echo "Note: 'appimagetool' not installed on host. Creating portable standalone archive..."
    tar -czf "${DIST_DIR}/DownloadForge-0.1.0-linux-x86_64-portable.tar.gz" -C "${APP_DIR}" .
    echo "Created standalone portable bundle: ${DIST_DIR}/DownloadForge-0.1.0-linux-x86_64-portable.tar.gz"
fi

echo "=========================================================="
echo " AppImage / Portable Bundle Generation Complete!"
echo "=========================================================="
