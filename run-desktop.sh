#!/usr/bin/env bash
# DownloadForge Native Desktop Launcher
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
BIN="$SCRIPT_DIR/desktop/build/downloadforge-desktop"

USER_RUNTIME="/run/user/$(id -u)"
if [[ -z "${XDG_RUNTIME_DIR:-}" ]] && [[ -d "$USER_RUNTIME" ]]; then
    export XDG_RUNTIME_DIR="$USER_RUNTIME"
fi

if [[ -z "${XAUTHORITY:-}" ]]; then
    for auth in "$USER_RUNTIME"/.mutter-Xwaylandauth* "$USER_RUNTIME/.Xauthority" "$HOME/.Xauthority"; do
        if [[ -f "$auth" ]]; then
            export XAUTHORITY="$auth"
            break
        fi
    done
fi

if [[ -n "${WAYLAND_DISPLAY:-}" ]] && [[ ! -e "${XDG_RUNTIME_DIR:-$USER_RUNTIME}/${WAYLAND_DISPLAY}" ]]; then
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
