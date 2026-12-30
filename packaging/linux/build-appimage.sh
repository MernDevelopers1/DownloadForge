#!/bin/bash
set -euo pipefail

# DownloadForge AppImage Generator
# Mental Model (MERN developer):
# Like bundling an Electron app or Node PKG bundle into a single standalone `.AppImage` executable
# that runs on any Linux distribution without system installation.

# Usage: build-appimage.sh [--portable]
#   Without options it needs `appimagetool` and builds DownloadForge-x86_64.AppImage.
#   --portable writes a .tar.gz of the same AppDir instead. It is NOT an AppImage: Qt is not
#   bundled (that needs linuxdeploy + its Qt plugin, Phase 12F), so it runs only where Qt 6 is
#   installed.
PORTABLE=0
for arg in "$@"; do
    case "${arg}" in
        --portable) PORTABLE=1 ;;
        *) echo "error: unknown option ${arg} (usage: build-appimage.sh [--portable])" >&2; exit 2 ;;
    esac
done
if [ "${PORTABLE}" -eq 0 ] && ! command -v appimagetool >/dev/null 2>&1; then
    echo "error: appimagetool is not installed, so no AppImage can be built." >&2
    echo "       Install appimagetool, or pass --portable for a .tar.gz bundle (not an AppImage)." >&2
    exit 3
fi

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_ROOT="$(cd "${SCRIPT_DIR}/../.." && pwd)"
APP_DIR="${PROJECT_ROOT}/packaging/linux/appimage/AppDir"
DIST_DIR="${PROJECT_ROOT}/packaging/dist"
PACKAGE_VERSION="${PACKAGE_VERSION:-$(python3 "$PROJECT_ROOT/scripts/release.py" version)}"
PACKAGE_VERSION="${PACKAGE_VERSION#v}"

echo "=========================================================="
echo " Preparing AppImage Bundle Directory"
echo "=========================================================="

# 1. Clean and initialize AppDir structure
rm -rf "${APP_DIR}"
mkdir -p "${APP_DIR}/usr/bin"
mkdir -p "${APP_DIR}/usr/lib"
mkdir -p "${APP_DIR}/usr/share/applications"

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

# App icons (Phase 13, P13-1): every hicolor size, and the 256 px one at the AppDir root.
# shellcheck source=lib.sh
source "${SCRIPT_DIR}/lib.sh"
df_install_icons "${PROJECT_ROOT}" "${APP_DIR}"
cp "${PROJECT_ROOT}/assets/branding/hicolor/256x256/downloadforge.png" "${APP_DIR}/downloadforge.png"

# The browser extension. The AppImage mount moves on every start, so the app copies this folder
# to the user's data folder before telling the user to "Load unpacked" it.
df_install_extension "${PROJECT_ROOT}" "${APP_DIR}"

# 4. Copy Release Binaries & Libraries (with torrent feature enabled)
cd "${PROJECT_ROOT}"
cargo build --release -p download-bridge -p download-ffi --features download-ffi/torrent

cp "${PROJECT_ROOT}/target/release/downloadforge-bridge" "${APP_DIR}/usr/bin/"
cp "${PROJECT_ROOT}/target/release/libdownload_ffi.so" "${APP_DIR}/usr/lib/"
strip --strip-unneeded "${APP_DIR}/usr/bin/downloadforge-bridge" || true
strip --strip-unneeded "${APP_DIR}/usr/lib/libdownload_ffi.so" || true

# The desktop app is the product: required.
# shellcheck source=lib.sh
source "${SCRIPT_DIR}/lib.sh"
df_require_desktop "${PROJECT_ROOT}/desktop/build/downloadforge-desktop"
cp "${PROJECT_ROOT}/desktop/build/downloadforge-desktop" "${APP_DIR}/usr/bin/"
strip --strip-unneeded "${APP_DIR}/usr/bin/downloadforge-desktop" || true

# 5. AppImage with appimagetool, or (only when asked) a portable .tar.gz
mkdir -p "${DIST_DIR}"
if [ "${PORTABLE}" -eq 0 ]; then
    echo "Running appimagetool..."
    appimagetool "${APP_DIR}" "${DIST_DIR}/DownloadForge-x86_64.AppImage"
    echo "Created: ${DIST_DIR}/DownloadForge-x86_64.AppImage"
else
    tar -czf "${DIST_DIR}/DownloadForge-${PACKAGE_VERSION}-linux-x86_64-portable.tar.gz" -C "${APP_DIR}" .
    echo "Created portable bundle (not an AppImage; needs Qt 6 installed): ${DIST_DIR}/DownloadForge-${PACKAGE_VERSION}-linux-x86_64-portable.tar.gz"
fi

echo "=========================================================="
echo " AppImage / Portable Bundle Generation Complete!"
echo "=========================================================="
