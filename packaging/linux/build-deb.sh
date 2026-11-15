#!/bin/bash
set -euo pipefail

# DownloadForge Debian Package Generator
# Bundles DownloadForge into a production-ready .deb archive that installs
# into /usr/bin and /usr/share. Builds from a temporary staging copy to ensure
# tracked files in packaging/linux/debian/ are never mutated.

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_ROOT="$(cd "${SCRIPT_DIR}/../.." && pwd)"
PACKAGE_NAME="downloadforge"
PACKAGE_VERSION="0.1.0"
ARCH="amd64"
DIST_DIR="${PROJECT_ROOT}/packaging/dist"

echo "=========================================================="
echo " Building Debian Package: ${PACKAGE_NAME}_${PACKAGE_VERSION}_${ARCH}.deb"
echo " Build host glibc floor: $(ldd --version | head -n 1)"
echo "=========================================================="

# Create temporary staging directory that is automatically cleaned up on exit
TEMP_STAGING=$(mktemp -d /tmp/downloadforge-deb.XXXXXX)
trap 'rm -rf "${TEMP_STAGING}"' EXIT

# 1. Compile Release Binaries (Cargo) with Torrent support enabled (F-10)
echo "[1/5] Compiling Rust release binaries (with torrent support)..."
cd "${PROJECT_ROOT}"
cargo build --release -p download-bridge -p download-ffi --features download-ffi/torrent

# 2. Stage Base Files into temporary directory
echo "[2/5] Staging base files into temporary packaging structure..."
cp -a "${PROJECT_ROOT}/packaging/linux/debian/." "${TEMP_STAGING}/"

mkdir -p "${TEMP_STAGING}/usr/bin"
mkdir -p "${TEMP_STAGING}/usr/lib"
mkdir -p "${TEMP_STAGING}/usr/share/applications"
mkdir -p "${TEMP_STAGING}/usr/share/icons/hicolor/128x128/apps"
mkdir -p "${TEMP_STAGING}/usr/share/icons/hicolor/scalable/apps"

# Copy downloadforge-bridge (native messaging host binary)
cp "${PROJECT_ROOT}/target/release/downloadforge-bridge" "${TEMP_STAGING}/usr/bin/"
strip --strip-unneeded "${TEMP_STAGING}/usr/bin/downloadforge-bridge" || true
chmod 755 "${TEMP_STAGING}/usr/bin/downloadforge-bridge"

# Copy libdownload_ffi.so
cp "${PROJECT_ROOT}/target/release/libdownload_ffi.so" "${TEMP_STAGING}/usr/lib/"
strip --strip-unneeded "${TEMP_STAGING}/usr/lib/libdownload_ffi.so" || true
chmod 755 "${TEMP_STAGING}/usr/lib/libdownload_ffi.so"

# The desktop app is the product: required (never a wrapper around the bridge).
# shellcheck source=lib.sh
source "${SCRIPT_DIR}/lib.sh"
df_require_desktop "${PROJECT_ROOT}/desktop/build/downloadforge-desktop"
cp "${PROJECT_ROOT}/desktop/build/downloadforge-desktop" "${TEMP_STAGING}/usr/bin/downloadforge"
strip --strip-unneeded "${TEMP_STAGING}/usr/bin/downloadforge" || true
chmod 755 "${TEMP_STAGING}/usr/bin/downloadforge"

# 3. Stage Assets & Desktop Integration
echo "[3/5] Staging branding assets and desktop entry..."
cp "${PROJECT_ROOT}/packaging/linux/downloadforge.desktop" "${TEMP_STAGING}/usr/share/applications/"
chmod 644 "${TEMP_STAGING}/usr/share/applications/downloadforge.desktop"

# Copy PNG and SVG app logos
if [ -f "${PROJECT_ROOT}/assets/branding/app-logo.png" ]; then
    cp "${PROJECT_ROOT}/assets/branding/app-logo.png" "${TEMP_STAGING}/usr/share/icons/hicolor/128x128/apps/downloadforge.png"
    chmod 644 "${TEMP_STAGING}/usr/share/icons/hicolor/128x128/apps/downloadforge.png"
fi

if [ -f "${PROJECT_ROOT}/assets/branding/app-logo.svg" ]; then
    cp "${PROJECT_ROOT}/assets/branding/app-logo.svg" "${TEMP_STAGING}/usr/share/icons/hicolor/scalable/apps/downloadforge.svg"
    chmod 644 "${TEMP_STAGING}/usr/share/icons/hicolor/scalable/apps/downloadforge.svg"
fi

# Ensure permissions on control directory and files (dpkg-deb requires 0755)
chmod 755 "${TEMP_STAGING}/DEBIAN"
chmod 755 "${TEMP_STAGING}/DEBIAN/postinst"
chmod 755 "${TEMP_STAGING}/DEBIAN/prerm"
chmod 644 "${TEMP_STAGING}/DEBIAN/control"

# 4. Dependencies (from the binaries' shared libraries: Qt 6, libc...) and installed size
echo "[4/5] Computing dependencies and installed size..."
SHLIB_DEPENDS="$(DF_PRIVATE_LIBDIR="${TEMP_STAGING}/usr/lib" df_shlib_depends \
    "${TEMP_STAGING}/usr/bin/downloadforge" "${TEMP_STAGING}/usr/bin/downloadforge-bridge" \
    "${TEMP_STAGING}/usr/lib/libdownload_ffi.so")"
if ! grep -q "libqt6widgets6" <<<"${SHLIB_DEPENDS}"; then
    echo "error: could not compute the Qt 6 dependencies (dpkg-shlibdeps: '${SHLIB_DEPENDS}')" >&2
    exit 1
fi
sed -i "/^Depends:/d; /^Recommends:/d" "${TEMP_STAGING}/DEBIAN/control"
sed -i "/^Architecture:/a Depends: ${SHLIB_DEPENDS}, ffmpeg" "${TEMP_STAGING}/DEBIAN/control"
INSTALLED_SIZE=$(du -sk "${TEMP_STAGING}" | awk '{print $1}')
sed -i "/^Installed-Size:/d" "${TEMP_STAGING}/DEBIAN/control"
echo "Installed-Size: ${INSTALLED_SIZE}" >> "${TEMP_STAGING}/DEBIAN/control"

# 5. Build Debian Package with dpkg-deb from temporary staging copy
echo "[5/5] Building .deb archive with dpkg-deb..."
mkdir -p "${DIST_DIR}"
OUTPUT_DEB="${DIST_DIR}/${PACKAGE_NAME}_${PACKAGE_VERSION}_${ARCH}.deb"
dpkg-deb --build --root-owner-group "${TEMP_STAGING}" "${OUTPUT_DEB}"

echo "=========================================================="
echo " Successfully created Debian package:"
echo " ${OUTPUT_DEB}"
echo " Size: $(du -h "${OUTPUT_DEB}" | awk '{print $1}')"
echo "=========================================================="
