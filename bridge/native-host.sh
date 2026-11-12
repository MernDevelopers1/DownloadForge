#!/usr/bin/env bash
# DownloadForge Native Messaging Host Launcher
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"

# Use the newest build: a stale release binary must never shadow a fresh debug one
# (it answered protocol v1 to a v2 extension).
REL="$PROJECT_ROOT/target/release/downloadforge-bridge"
DBG="$PROJECT_ROOT/target/debug/downloadforge-bridge"
BINARY="$REL"
if [[ ! -f "$REL" ]] || [[ -f "$DBG" && "$DBG" -nt "$REL" ]]; then
    BINARY="$DBG"
fi

if [[ ! -f "$BINARY" ]]; then
    echo "[DownloadForge] Error: Bridge binary not found at $BINARY. Please run 'cargo build -p download-bridge' first." >&2
    exit 1
fi

exec "$BINARY" "$@"
