#!/usr/bin/env bash
# Register DownloadForge Native Messaging Hosts for Linux Browsers
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
HOST_SH="$SCRIPT_DIR/native-host.sh"

if [[ ! -x "$HOST_SH" ]]; then
    chmod +x "$HOST_SH"
fi

CHROME_MANIFEST="{
  \"name\": \"com.downloadforge.nativehost\",
  \"description\": \"DownloadForge Browser Integration Bridge\",
  \"path\": \"$HOST_SH\",
  \"type\": \"stdio\",
  \"allowed_origins\": [
    \"chrome-extension://*/\"
  ]
}"

CHROME_COMPAT_MANIFEST="{
  \"name\": \"com.awesome.downloader\",
  \"description\": \"DownloadForge Compatibility Bridge\",
  \"path\": \"$HOST_SH\",
  \"type\": \"stdio\",
  \"allowed_origins\": [
    \"chrome-extension://*/\"
  ]
}"

FIREFOX_MANIFEST="{
  \"name\": \"com.downloadforge.nativehost\",
  \"description\": \"DownloadForge Browser Integration Bridge\",
  \"path\": \"$HOST_SH\",
  \"type\": \"stdio\",
  \"allowed_extensions\": [
    \"downloadforge@native.local\",
    \"awesome-downloader@morluto.local\"
  ]
}"

FIREFOX_COMPAT_MANIFEST="{
  \"name\": \"com.awesome.downloader\",
  \"description\": \"DownloadForge Compatibility Bridge\",
  \"path\": \"$HOST_SH\",
  \"type\": \"stdio\",
  \"allowed_extensions\": [
    \"downloadforge@native.local\",
    \"awesome-downloader@morluto.local\"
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
