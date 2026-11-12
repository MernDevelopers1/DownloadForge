#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
WORKSPACE_ROOT="$(cd "${SCRIPT_DIR}/../.." && pwd)"

export PATH="/home/mern-developer/.local/share/android-sdk/platform-tools:${PATH}"

echo "=== DownloadForge Android Process-Kill & Resume Verification ==="

# 1. Check device connectivity
DEVICE_STATUS=$(adb devices | grep -v "List" | grep "device" || true)
if [ -z "${DEVICE_STATUS}" ]; then
    echo "ERROR: No authorized adb device found. Please authorize device on phone screen."
    adb devices
    exit 1
fi
echo "Target device connected."

echo "=== Ensuring latest APK is installed ==="
adb install -r "${WORKSPACE_ROOT}/android/app/build/outputs/apk/debug/app-debug.apk"

# 2. Build testkit device_server binary
echo "=== Building testkit device_server ==="
cd "${WORKSPACE_ROOT}"
cargo build -p download-testkit --example device_server

SERVER_BIN="${WORKSPACE_ROOT}/target/debug/examples/device_server"
BYTES=$(( 20 * 1024 * 1024 )) # 20 MiB
THROTTLE_MS=30                # 30 ms per 64KB (~2.1 MB/s, ~10s duration)

# 3. Start device_server in background
SERVER_LOG=$(mktemp)
"${SERVER_BIN}" "${BYTES}" "${THROTTLE_MS}" > "${SERVER_LOG}" 2>&1 &
SERVER_PID=$!

cleanup() {
    echo "Cleaning up server PID ${SERVER_PID}..."
    kill -9 "${SERVER_PID}" 2>/dev/null || true
    rm -f "${SERVER_LOG}"
}
trap cleanup EXIT

# Wait for server info
PORT=""
EXPECTED_SHA=""
for i in {1..20}; do
    if grep -q "url http://127.0.0.1:" "${SERVER_LOG}"; then
        PORT=$(grep "url http://127.0.0.1:" "${SERVER_LOG}" | sed -E 's/.*:([0-9]+)\/.*/\1/')
        EXPECTED_SHA=$(grep "sha256 " "${SERVER_LOG}" | awk '{print $2}')
        break
    fi
    sleep 0.2
done

if [ -z "${PORT}" ] || [ -z "${EXPECTED_SHA}" ]; then
    echo "ERROR: Failed to start device_server"
    cat "${SERVER_LOG}"
    exit 1
fi

echo "device_server running on port ${PORT}"
echo "Expected SHA-256: ${EXPECTED_SHA}"

# 4. Reverse TCP port to device
adb reverse "tcp:${PORT}" "tcp:${PORT}"

# 5. Clean prior test file
adb shell run-as com.downloadforge.app.debug rm -f files/downloads/kill_fixture.bin || true

# 6. Bring app to foreground and trigger download via TestDownloadReceiver
echo "Launching app in foreground..."
adb shell am start -n com.downloadforge.app.debug/com.downloadforge.app.ui.MainActivity
sleep 1

TEST_URL="http://127.0.0.1:${PORT}/files/fixture.bin"
echo "Triggering download of ${TEST_URL} via broadcast..."
adb shell am broadcast -a com.downloadforge.app.TEST_DOWNLOAD \
    -n com.downloadforge.app.debug/com.downloadforge.app.TestDownloadReceiver \
    --es url "${TEST_URL}" \
    --es filename "kill_fixture.bin" \
    --ei connections 4

# 7. Wait for download to start and get partway through
sleep 2

# 8. Locate app PID and kill -9 mid-flight
APP_PID=$(adb shell pidof com.downloadforge.app.debug || true)
if [ -z "${APP_PID}" ]; then
    # Try looking in ps
    APP_PID=$(adb shell ps -A | grep "com.downloadforge.app.debug" | awk '{print $2}' | head -n 1 || true)
fi

if [ -z "${APP_PID}" ]; then
    echo "ERROR: App process com.downloadforge.app.debug not found running."
    exit 1
fi

echo "Killing app process ${APP_PID} with kill -9 mid-flight..."
adb shell "kill -9 ${APP_PID} 2>/dev/null || run-as com.downloadforge.app.debug kill -9 ${APP_PID}"

sleep 1
# Verify killed
NEW_PID=$(adb shell pidof com.downloadforge.app.debug || true)
if [ -n "${NEW_PID}" ] && [ "${NEW_PID}" = "${APP_PID}" ]; then
    echo "ERROR: Failed to kill process ${APP_PID}"
    exit 1
fi
echo "Process ${APP_PID} killed successfully."

# 9. Relaunch app to trigger resumeInterrupted()
echo "Relaunching app to resume interrupted download..."
adb shell am start -n com.downloadforge.app.debug/com.downloadforge.app.ui.MainActivity

# 10. Poll for completion of kill_fixture.bin
echo "Waiting for resumed download to complete..."
COMPLETED=0
for i in {1..60}; do
    CURRENT_SIZE=$(adb shell run-as com.downloadforge.app.debug stat -c %s files/downloads/kill_fixture.bin 2>/dev/null || echo "0")
    CURRENT_SIZE=$(echo "${CURRENT_SIZE}" | tr -dc '0-9')
    if [ "${CURRENT_SIZE:-0}" -eq "${BYTES}" ]; then
        COMPLETED=1
        break
    fi
    sleep 1
done

if [ "${COMPLETED}" -ne 1 ]; then
    echo "ERROR: Download did not complete within 60 seconds after resume (current size: ${CURRENT_SIZE:-0}/${BYTES})"
    exit 1
fi

# 11. Verify SHA-256 checksum
ACTUAL_SHA=$(adb shell run-as com.downloadforge.app.debug sha256sum files/downloads/kill_fixture.bin | awk '{print $1}')
echo "Actual SHA-256:   ${ACTUAL_SHA}"
echo "Expected SHA-256: ${EXPECTED_SHA}"

if [ "${ACTUAL_SHA}" = "${EXPECTED_SHA}" ]; then
    echo "SUCCESS: Checksum matches byte-for-byte after mid-run kill -9 and resume!"
else
    echo "FAILURE: Checksum mismatch after resume!"
    exit 1
fi

