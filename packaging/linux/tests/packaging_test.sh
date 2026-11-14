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

[ "${fails}" -eq 0 ] || { echo "${fails} packaging check(s) failed"; exit 1; }
echo "all packaging checks passed"
