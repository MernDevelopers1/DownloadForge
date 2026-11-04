#!/usr/bin/env bash
# DownloadForge Native Desktop Launcher
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
BIN="$SCRIPT_DIR/desktop/build/downloadforge-desktop"

if [[ -z "${XDG_RUNTIME_DIR:-}" ]] && [[ -d "/run/user/1000" ]]; then
    export XDG_RUNTIME_DIR="/run/user/1000"
fi

if [[ -z "${XAUTHORITY:-}" ]]; then
    for auth in /run/user/1000/.mutter-Xwaylandauth* /run/user/1000/.Xauthority /home/mern-developer/.Xauthority; do
        if [[ -f "$auth" ]]; then
            export XAUTHORITY="$auth"
            break
        fi
    done
fi

if [[ -n "${WAYLAND_DISPLAY:-}" ]] && [[ ! -e "${XDG_RUNTIME_DIR:-/run/user/1000}/${WAYLAND_DISPLAY}" ]]; then
    unset WAYLAND_DISPLAY
fi

if [[ -z "${DISPLAY:-}" ]]; then
    export DISPLAY=":0"
fi


if [[ ! -x "$BIN" ]]; then
    echo "[DownloadForge] Desktop binary not found at $BIN. Building now..."
    cmake --build "$SCRIPT_DIR/desktop/build"
fi

exec "$BIN" "$@"
