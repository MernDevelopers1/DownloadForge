# Shared helpers for the Linux packaging scripts (sourced; tested by tests/packaging_test.sh).

# The Qt desktop app is the product: a package without it is refused (exit 3). An earlier
# version silently installed a wrapper around the native-messaging bridge instead.
df_require_desktop() {
    if [ ! -x "$1" ]; then
        echo "error: the desktop app is not built ($1)." >&2
        echo "       Build it first: cmake -S desktop -B desktop/build && cmake --build desktop/build" >&2
        exit 3
    fi
}

# Prints the Debian dependency list (libc6 (>= ...), libqt6widgets6 (>= ...), ...) of the given
# ELF files, computed by dpkg-shlibdeps so the package names fit the build distribution.
# Libraries shipped in the same package (libdownload_ffi.so) are found with DF_PRIVATE_LIBDIR.
df_shlib_depends() {
    local tmp out
    tmp="$(mktemp -d)"
    mkdir -p "${tmp}/debian"
    : > "${tmp}/debian/control"
    local args=()
    for f in "$@"; do args+=("-e$(readlink -f "$f")"); done
    if [ -n "${DF_PRIVATE_LIBDIR:-}" ]; then args=("-l$(readlink -f "${DF_PRIVATE_LIBDIR}")" "${args[@]}"); fi
    out="$(cd "${tmp}" && dpkg-shlibdeps -O --ignore-missing-info "${args[@]}" 2>/dev/null)"
    rm -rf "${tmp}"
    sed -n 's/^shlibs:Depends=//p' <<<"${out}"
}

# Installs the generated app icons (assets/branding/hicolor/<N>x<N>, from desktop/tools/
# icon_generator) into <dest>/usr/share/icons/hicolor, one folder per size, plus the scalable SVG.
df_install_icons() {
    local root="$1" dest="$2" dir size
    for dir in "${root}"/assets/branding/hicolor/*x*; do
        size="$(basename "${dir}")"
        install -D -m 644 "${dir}/downloadforge.png" "${dest}/usr/share/icons/hicolor/${size}/apps/downloadforge.png"
    done
    install -D -m 644 "${root}/assets/branding/app-logo.svg" "${dest}/usr/share/icons/hicolor/scalable/apps/downloadforge.svg"
}

# Builds the browser extension (extension/build.mjs) and installs the unpacked Chrome and Firefox
# folders plus the install guide into <dest>/usr/share/downloadforge/extension. "Load unpacked"
# needs a folder that stays put; the app's "Install browser extension" dialog points there.
# The Chrome build keeps the manifest "key", so it gets the ID the native host allows.
df_install_extension() {
    local root="$1" dest="$2"
    local out="${dest}/usr/share/downloadforge/extension"
    if ! command -v node >/dev/null 2>&1; then
        echo "error: Node.js is needed to build the browser extension (extension/build.mjs)." >&2
        exit 3
    fi
    node "${root}/extension/build.mjs" --no-zip >/dev/null
    rm -rf "${out}"
    mkdir -p "${out}"
    cp -r "${root}/extension/dist/chrome" "${out}/chrome"
    cp -r "${root}/extension/dist/firefox" "${out}/firefox"
    install -m 644 "${root}/packaging/linux/INSTALL-EXTENSION.txt" "${out}/INSTALL-EXTENSION.txt"
    find "${out}" -type d -exec chmod 755 {} +
    find "${out}" -type f -exec chmod 644 {} +
}
