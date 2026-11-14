#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
WORKSPACE_ROOT="$(cd "${SCRIPT_DIR}/../.." && pwd)"

export JAVA_HOME="${JAVA_HOME:-$HOME/.local/lib/jdk-17}"
export ANDROID_HOME="${ANDROID_HOME:-$HOME/.local/share/android-sdk}"
export ANDROID_NDK_HOME="${ANDROID_NDK_HOME:-${ANDROID_HOME}/ndk/26.1.10909125}"
export PATH="${JAVA_HOME}/bin:${ANDROID_HOME}/cmdline-tools/latest/bin:${ANDROID_HOME}/platform-tools:${HOME}/.cargo/bin:${PATH}"

echo "=== Building DownloadForge Android Native JNI Libraries ==="
cd "${WORKSPACE_ROOT}"
cargo ndk -t arm64-v8a -t x86_64 -o "${WORKSPACE_ROOT}/android/app/src/main/jniLibs" build --package download-jni --release

echo "=== Generating UniFFI Kotlin Bindings ==="
cargo run --quiet -p download-jni --features cli --bin uniffi-bindgen -- generate \
    target/aarch64-linux-android/release/libdownload_jni.so \
    --language kotlin \
    --out-dir "${WORKSPACE_ROOT}/android/app/src/main/java"

BUILD_TYPE="debug"
GRADLE_TASK="assembleDebug"
if [[ "${1:-}" == "--release" ]]; then
    BUILD_TYPE="release"
    GRADLE_TASK="assembleRelease"
fi

echo "=== Building Android APK (${BUILD_TYPE}) ==="
cd "${WORKSPACE_ROOT}/android"
./gradlew "${GRADLE_TASK}"

echo "=== APK Built Successfully ==="
ls -lh "${WORKSPACE_ROOT}/android/app/build/outputs/apk/${BUILD_TYPE}"/*.apk
