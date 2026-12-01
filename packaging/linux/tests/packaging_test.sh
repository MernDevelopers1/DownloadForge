#!/bin/bash
# Phase 12 review (F-G, F-J): the Linux packaging scripts must not ship something that is not
# what it says. Run by ctest (packaging_linux); usage: packaging_test.sh <desktop binary>.
set -uo pipefail
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
LINUX="$(cd "${HERE}/.." && pwd)"
DESKTOP_BIN="${1:-}"
fails=0
check() { if eval "$2"; then echo "PASS $1"; else echo "FAIL $1"; fails=$((fails + 1)); fi; }

# 1. No appimagetool and no --portable: refuse before building anything (exit 3), and say why.
bare="$(mktemp -d)"
for t in bash dirname mkdir rm cp chmod cat; do ln -s "$(command -v $t)" "${bare}/$t"; done
out="$(PATH="${bare}" "${bare}/bash" "${LINUX}/build-appimage.sh" 2>&1)"; rc=$?
check "appimage without appimagetool exits 3 (was ${rc})" '[ "${rc}" -eq 3 ]'
check "appimage says to pass --portable" 'grep -q -- "--portable" <<<"${out}"'
out="$(PATH="${bare}" "${bare}/bash" "${LINUX}/build-appimage.sh" --bogus 2>&1)"; rc=$?
check "appimage rejects unknown options (was ${rc})" '[ "${rc}" -eq 2 ]'
rm -rf "${bare}"

# shellcheck source=../lib.sh
source "${LINUX}/lib.sh"

# 2. A missing desktop binary is an error, never a wrapper around the bridge.
( df_require_desktop "/nonexistent/downloadforge-desktop" ) >/dev/null 2>&1; rc=$?
check "missing desktop binary is refused (was ${rc})" '[ "${rc}" -eq 3 ]'

# 3. The package depends on the Qt libraries the desktop binary links against.
if [ -n "${DESKTOP_BIN}" ] && [ -x "${DESKTOP_BIN}" ]; then
    deps="$(df_shlib_depends "${DESKTOP_BIN}")"
    check "Depends lists Qt6 Widgets (${deps})" 'grep -q "libqt6widgets6" <<<"${deps}"'
    check "Depends lists Qt6 Network" 'grep -q "libqt6network6" <<<"${deps}"'
    check "Depends lists libc6" 'grep -q "libc6" <<<"${deps}"'
else
    echo "SKIP shlib depends: no desktop binary given"
fi

# 4. Phase 13 (P13-1): every generated hicolor size lands in its own folder (the 1024 px master
#    used to be installed as the 128x128 icon) and the scalable SVG is the generated master.
icons="$(mktemp -d)"
( df_install_icons "${LINUX}/../.." "${icons}" ) >/dev/null 2>&1; rc=$?
check "icons installed (was ${rc})" '[ "${rc}" -eq 0 ]'
for s in 16 24 32 48 64 128 256 512; do
    f="${icons}/usr/share/icons/hicolor/${s}x${s}/apps/downloadforge.png"
    check "hicolor ${s}x${s} is ${s} px" 'file "${f}" 2>/dev/null | grep -q "${s} x ${s}"'
done
check "scalable icon installed" '[ -s "${icons}/usr/share/icons/hicolor/scalable/apps/downloadforge.svg" ]'
rm -rf "${icons}"

# 5. The browser extension ships unpacked at a fixed path, for Chrome "Load unpacked" and
#    Firefox "Load Temporary Add-on". The Chrome build keeps the "key" (the fixed, allowed ID).
if command -v node >/dev/null 2>&1; then
    ext="$(mktemp -d)"
    ( df_install_extension "${LINUX}/../.." "${ext}" ) >/dev/null 2>&1; rc=$?
    check "extension installed (was ${rc})" '[ "${rc}" -eq 0 ]'
    base="${ext}/usr/share/downloadforge/extension"
    check "chrome build has the manifest key" 'grep -q "\"key\"" "${base}/chrome/manifest.json"'
    check "chrome build has its service worker" '[ -s "${base}/chrome/background.js" ]'
    check "firefox build has the gecko ID" 'grep -q "downloadforge@native.local" "${base}/firefox/manifest.json"'
    check "no test files shipped" '[ -z "$(find "${base}" -name "*.test.cjs")" ]'
    check "install guide shipped" 'grep -q "/usr/share/downloadforge/extension/chrome" "${base}/INSTALL-EXTENSION.txt"'
    rm -rf "${ext}"
else
    echo "SKIP extension: node not found"
fi

[ "${fails}" -eq 0 ] || { echo "${fails} packaging check(s) failed"; exit 1; }
echo "all packaging checks passed"
