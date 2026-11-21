#!/usr/bin/env bash
# Register DownloadForge Native Messaging Hosts for Linux Browsers
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
HOST_SH="$SCRIPT_DIR/native-host.sh"

if [[ ! -x "$HOST_SH" ]]; then
    chmod +x "$HOST_SH"
fi

# Chrome does NOT allow wildcards in allowed_origins (e.g. chrome-extension://*/ is rejected).
# Read allowed Chromium IDs from extension/allowed-ids.json (single source of truth).
ALLOWED_JSON="$SCRIPT_DIR/../extension/allowed-ids.json"
EXT_IDS=()
if [ -f "$ALLOWED_JSON" ]; then
    while IFS= read -r id; do
        if [ -n "$id" ]; then EXT_IDS+=("$id"); fi
    done < <(grep -oE '"[a-p]{32}"' "$ALLOWED_JSON" | tr -d '"')
fi
if [ ${#EXT_IDS[@]} -eq 0 ]; then
    EXT_IDS=("enfndmailbgoackchcchkpnemhakhoci" "knldjmfmopnpolahpmmgbagdohdnhkik" "dbnjkkbpijeedjeobakkomeninodanfi")
fi

# Dynamically discover any other unpacked IDs from Preferences
# Chrome gives an unpacked extension an ID derived from the folder it was loaded from, so a
# fresh "Load unpacked" usually has an ID that is in no list. The settings object nests other
# objects before "path", so it is parsed as JSON (python3) rather than matched with a regex.
discover_unpacked_ids() {
    local pref="$1"
    if command -v python3 >/dev/null 2>&1; then
        python3 - "$pref" <<'PY' 2>/dev/null || true
import json, re, sys
try:
    settings = json.load(open(sys.argv[1], encoding="utf-8")).get("extensions", {}).get("settings", {})
except Exception:
    sys.exit(0)
for ext_id, s in settings.items():
    path = str(s.get("path", "")) if isinstance(s, dict) else ""
    if re.fullmatch(r"[a-p]{32}", ext_id) and re.search(r"downloadforge|awesome", path, re.I):
        print(ext_id)
PY
    else
        grep -oE '"[a-p]{32}":\{[^}]*"path":"[^"]*(downloadforge|awesome)[^"]*"' "$pref" 2>/dev/null | cut -d'"' -f2 || true
    fi
}

for pref in "$HOME"/.config/{google-chrome,chromium,BraveSoftware/Brave-Browser,microsoft-edge}/*/{Preferences,"Secure Preferences"}; do
    if [ -f "$pref" ]; then
        while IFS= read -r found_id; do
            if [ -n "$found_id" ]; then
                EXT_IDS+=("$found_id")
                echo "[DownloadForge] Found unpacked extension $found_id in $pref"
            fi
        done < <(discover_unpacked_ids "$pref")
    fi
done

# Deduplicate IDs
mapfile -t UNIQUE_IDS < <(printf "%s\n" "${EXT_IDS[@]}" | sort -u)

ORIGINS_JSON=""
for id in "${UNIQUE_IDS[@]}"; do
    if [ -n "$ORIGINS_JSON" ]; then
        ORIGINS_JSON="${ORIGINS_JSON},"
    fi
    ORIGINS_JSON="${ORIGINS_JSON}
    \"chrome-extension://${id}/\""
done

CHROME_MANIFEST="{
  \"name\": \"com.downloadforge.nativehost\",
  \"description\": \"DownloadForge Browser Integration Bridge\",
  \"path\": \"$HOST_SH\",
  \"type\": \"stdio\",
  \"allowed_origins\": [${ORIGINS_JSON}
  ]
}"

CHROME_COMPAT_MANIFEST="{
  \"name\": \"com.awesome.downloader\",
  \"description\": \"DownloadForge Compatibility Bridge\",
  \"path\": \"$HOST_SH\",
  \"type\": \"stdio\",
  \"allowed_origins\": [${ORIGINS_JSON}
  ]
}"

FF_EXTS=()
if [ -f "$ALLOWED_JSON" ]; then
    while IFS= read -r id; do
        if [ -n "$id" ]; then FF_EXTS+=("$id"); fi
    done < <(grep -oE '"[^"]+@[^"]+"' "$ALLOWED_JSON" | tr -d '"')
fi
if [ ${#FF_EXTS[@]} -eq 0 ]; then
    FF_EXTS=("downloadforge@native.local" "awesome-downloader@morluto.local")
fi

FF_EXTS_JSON=""
for id in "${FF_EXTS[@]}"; do
    if [ -n "$FF_EXTS_JSON" ]; then
        FF_EXTS_JSON="${FF_EXTS_JSON},"
    fi
    FF_EXTS_JSON="${FF_EXTS_JSON}
    \"${id}\""
done

FIREFOX_MANIFEST="{
  \"name\": \"com.downloadforge.nativehost\",
  \"description\": \"DownloadForge Browser Integration Bridge\",
  \"path\": \"$HOST_SH\",
  \"type\": \"stdio\",
  \"allowed_extensions\": [${FF_EXTS_JSON}
  ]
}"

FIREFOX_COMPAT_MANIFEST="{
  \"name\": \"com.awesome.downloader\",
  \"description\": \"DownloadForge Compatibility Bridge\",
  \"path\": \"$HOST_SH\",
  \"type\": \"stdio\",
  \"allowed_extensions\": [${FF_EXTS_JSON}
  ]
}"

# 1. Mozilla Firefox
FF_DIR="$HOME/.mozilla/native-messaging-hosts"
mkdir -p "$FF_DIR"
echo "$FIREFOX_MANIFEST" > "$FF_DIR/com.downloadforge.nativehost.json"
echo "$FIREFOX_COMPAT_MANIFEST" > "$FF_DIR/com.awesome.downloader.json"
echo "[DownloadForge] Registered Firefox native host at $FF_DIR"

# 2. Chromium-based browsers
CHROMIUM_DIRS=(
    "$HOME/.config/google-chrome/NativeMessagingHosts"
    "$HOME/.config/chromium/NativeMessagingHosts"
    "$HOME/.config/BraveSoftware/Brave-Browser/NativeMessagingHosts"
    "$HOME/.config/microsoft-edge/NativeMessagingHosts"
)

for target_dir in "${CHROMIUM_DIRS[@]}"; do
    mkdir -p "$target_dir"
    echo "$CHROME_MANIFEST" > "$target_dir/com.downloadforge.nativehost.json"
    echo "$CHROME_COMPAT_MANIFEST" > "$target_dir/com.awesome.downloader.json"
    echo "[DownloadForge] Registered Chromium native host at $target_dir"
done

echo "[DownloadForge] All Linux browser native messaging hosts successfully registered!"
