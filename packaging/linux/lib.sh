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
