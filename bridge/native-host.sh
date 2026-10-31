#!/usr/bin/env bash
# DownloadForge Native Messaging Host Launcher
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"

# Prefer release binary if available, otherwise use debug
BINARY="$PROJECT_ROOT/target/release/downloadforge-bridge"
if [[ ! -f "$BINARY" ]]; then
    BINARY="$PROJECT_ROOT/target/debug/downloadforge-bridge"
fi

if [[ ! -f "$BINARY" ]]; then
    echo "[DownloadForge] Error: Bridge binary not found at $BINARY. Please run 'cargo build -p download-bridge' first." >&2
    exit 1
fi

exec "$BINARY" "$@"
