#!/bin/bash
set -euo pipefail

# DownloadForge Debian Package Generator
# Mental Model (MERN developer):
# Like running `npm pack` or `electron-builder` to bundle your React + Express code
# into a production-ready `.deb` archive that installs globally into `/usr/bin` and `/usr/share`.

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_ROOT="$(cd "${SCRIPT_DIR}/../.." && pwd)"
PACKAGE_NAME="downloadforge"
PACKAGE_VERSION="0.1.0"
ARCH="amd64"
DIST_DIR="${PROJECT_ROOT}/packaging/dist"
STAGING_DIR="${PROJECT_ROOT}/packaging/linux/debian"

echo "=========================================================="
echo " Building Debian Package: ${PACKAGE_NAME}_${PACKAGE_VERSION}_${ARCH}.deb"
echo "=========================================================="

# 1. Compile Release Binaries (Cargo)
echo "[1/5] Compiling Rust release binaries..."
cd "${PROJECT_ROOT}"
cargo build --release -p download-bridge -p download-ffi

# 2. Stage Binaries and Shared Libraries
echo "[2/5] Staging binaries and shared libraries into package structure..."
mkdir -p "${STAGING_DIR}/usr/bin"
mkdir -p "${STAGING_DIR}/usr/lib"
mkdir -p "${STAGING_DIR}/usr/share/applications"
mkdir -p "${STAGING_DIR}/usr/share/icons/hicolor/128x128/apps"
mkdir -p "${STAGING_DIR}/usr/share/icons/hicolor/scalable/apps"

# Copy downloadforge-bridge (native messaging host binary)
cp "${PROJECT_ROOT}/target/release/downloadforge-bridge" "${STAGING_DIR}/usr/bin/"
strip --strip-unneeded "${STAGING_DIR}/usr/bin/downloadforge-bridge" || true
chmod 755 "${STAGING_DIR}/usr/bin/downloadforge-bridge"

# Copy libdownload_ffi.so
cp "${PROJECT_ROOT}/target/release/libdownload_ffi.so" "${STAGING_DIR}/usr/lib/"
strip --strip-unneeded "${STAGING_DIR}/usr/lib/libdownload_ffi.so" || true
chmod 755 "${STAGING_DIR}/usr/lib/libdownload_ffi.so"

# The desktop app is the product: required (never a wrapper around the bridge).
# shellcheck source=lib.sh
source "${SCRIPT_DIR}/lib.sh"
df_require_desktop "${PROJECT_ROOT}/desktop/build/downloadforge-desktop"
cp "${PROJECT_ROOT}/desktop/build/downloadforge-desktop" "${STAGING_DIR}/usr/bin/downloadforge"
strip --strip-unneeded "${STAGING_DIR}/usr/bin/downloadforge" || true
chmod 755 "${STAGING_DIR}/usr/bin/downloadforge"

# 3. Stage Assets & Desktop Integration
echo "[3/5] Staging branding assets and desktop entry..."
cp "${PROJECT_ROOT}/packaging/linux/downloadforge.desktop" "${STAGING_DIR}/usr/share/applications/"
chmod 644 "${STAGING_DIR}/usr/share/applications/downloadforge.desktop"

# Copy PNG and SVG app logos
if [ -f "${PROJECT_ROOT}/assets/branding/app-logo.png" ]; then
    cp "${PROJECT_ROOT}/assets/branding/app-logo.png" "${STAGING_DIR}/usr/share/icons/hicolor/128x128/apps/downloadforge.png"
    chmod 644 "${STAGING_DIR}/usr/share/icons/hicolor/128x128/apps/downloadforge.png"
fi

if [ -f "${PROJECT_ROOT}/assets/branding/app-logo.svg" ]; then
    cp "${PROJECT_ROOT}/assets/branding/app-logo.svg" "${STAGING_DIR}/usr/share/icons/hicolor/scalable/apps/downloadforge.svg"
    chmod 644 "${STAGING_DIR}/usr/share/icons/hicolor/scalable/apps/downloadforge.svg"
fi

# Ensure permissions on control directory and files (dpkg-deb requires 0755)
chmod 755 "${STAGING_DIR}/DEBIAN"
chmod 755 "${STAGING_DIR}/DEBIAN/postinst"
chmod 755 "${STAGING_DIR}/DEBIAN/prerm"
chmod 644 "${STAGING_DIR}/DEBIAN/control"

# 4. Dependencies (from the binaries' shared libraries: Qt 6, libc...) and installed size
echo "[4/5] Computing dependencies and installed size..."
SHLIB_DEPENDS="$(DF_PRIVATE_LIBDIR="${STAGING_DIR}/usr/lib" df_shlib_depends \
    "${STAGING_DIR}/usr/bin/downloadforge" "${STAGING_DIR}/usr/bin/downloadforge-bridge" \
    "${STAGING_DIR}/usr/lib/libdownload_ffi.so")"
if ! grep -q "libqt6widgets6" <<<"${SHLIB_DEPENDS}"; then
    echo "error: could not compute the Qt 6 dependencies (dpkg-shlibdeps: '${SHLIB_DEPENDS}')" >&2
    exit 1
fi
sed -i "/^Depends:/d; /^Recommends:/d" "${STAGING_DIR}/DEBIAN/control"
sed -i "/^Architecture:/a Depends: ${SHLIB_DEPENDS}, ffmpeg" "${STAGING_DIR}/DEBIAN/control"
INSTALLED_SIZE=$(du -sk "${STAGING_DIR}" | awk '{print $1}')
sed -i "/^Installed-Size:/d" "${STAGING_DIR}/DEBIAN/control"
echo "Installed-Size: ${INSTALLED_SIZE}" >> "${STAGING_DIR}/DEBIAN/control"

# 5. Build Debian Package with dpkg-deb
echo "[5/5] Building .deb archive with dpkg-deb..."
mkdir -p "${DIST_DIR}"
OUTPUT_DEB="${DIST_DIR}/${PACKAGE_NAME}_${PACKAGE_VERSION}_${ARCH}.deb"
dpkg-deb --build --root-owner-group "${STAGING_DIR}" "${OUTPUT_DEB}"

echo "=========================================================="
echo " Successfully created Debian package:"
echo " ${OUTPUT_DEB}"
echo " Size: $(du -h "${OUTPUT_DEB}" | awk '{print $1}')"
echo "=========================================================="
