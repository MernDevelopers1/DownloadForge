#!/bin/bash
set -euo pipefail

# DownloadForge Windows Portable Zip Packager
# Bundles the Windows binaries, assets, and native host configs into a standalone zip file.

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_ROOT="$(cd "${SCRIPT_DIR}/../.." && pwd)"
DIST_DIR="${PROJECT_ROOT}/packaging/dist"
STAGE_DIR="${PROJECT_ROOT}/packaging/dist/DownloadForge-portable-win64"
VERSION="$(python3 "$PROJECT_ROOT/scripts/release.py" version)"

echo "=========================================================="
echo " Packaging DownloadForge Windows Portable Zip"
echo "=========================================================="

mkdir -p "${DIST_DIR}"
rm -rf "${STAGE_DIR}"
mkdir -p "${STAGE_DIR}/assets"

# Check available binary sources (cross-compiled or release)
RUST_BIN_DIR="${PROJECT_ROOT}/target/x86_64-pc-windows-gnu/release"
if [ ! -d "${RUST_BIN_DIR}" ]; then
    RUST_BIN_DIR="${PROJECT_ROOT}/target/release"
fi

if [ -f "${RUST_BIN_DIR}/downloadforge-bridge.exe" ]; then
    cp "${RUST_BIN_DIR}/downloadforge-bridge.exe" "${STAGE_DIR}/"
fi
if [ -f "${RUST_BIN_DIR}/download_ffi.dll" ]; then
    cp "${RUST_BIN_DIR}/download_ffi.dll" "${STAGE_DIR}/"
fi
if [ -f "${PROJECT_ROOT}/desktop/build/Release/downloadforge.exe" ]; then
    cp "${PROJECT_ROOT}/desktop/build/Release/downloadforge.exe" "${STAGE_DIR}/"
elif [ -f "${PROJECT_ROOT}/desktop/build/downloadforge.exe" ]; then
    cp "${PROJECT_ROOT}/desktop/build/downloadforge.exe" "${STAGE_DIR}/"
fi

# Copy assets and manifests
if [ -d "${PROJECT_ROOT}/assets" ]; then
    cp -r "${PROJECT_ROOT}/assets/"* "${STAGE_DIR}/assets/"
fi
if [ -f "${PROJECT_ROOT}/bridge/com.downloadforge.nativehost.json" ]; then
    cp "${PROJECT_ROOT}/bridge/com.downloadforge.nativehost.json" "${STAGE_DIR}/"
fi
if [ -f "${PROJECT_ROOT}/bridge/com.downloadforge.nativehost.firefox.json" ]; then
    cp "${PROJECT_ROOT}/bridge/com.downloadforge.nativehost.firefox.json" "${STAGE_DIR}/"
fi
if [ -f "${PROJECT_ROOT}/bridge/register-windows-host.ps1" ]; then
    cp "${PROJECT_ROOT}/bridge/register-windows-host.ps1" "${STAGE_DIR}/"
fi

# Package into zip
ZIP_OUT="${DIST_DIR}/DownloadForge-${VERSION}-windows-x64-portable.zip"
rm -f "${ZIP_OUT}"
(cd "${STAGE_DIR}" && zip -qr "${ZIP_OUT}" .)

echo "Created: ${ZIP_OUT}"
echo "=========================================================="

