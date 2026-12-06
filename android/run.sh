#!/usr/bin/env bash
# Build, install and launch the SCX2 Android app.
#
# Usage:
#   android/run.sh                 # use a connected phone/tablet
#   android/run.sh --avd AVD_NAME  # boot an emulator first (demo mode works)
#   android/run.sh --release       # install the release APK instead of debug
#
# The APK is self-contained: the Rust core is cross-compiled for arm64-v8a
# and x86_64, then UniFFI generates the Kotlin binding before Gradle compiles.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
ANDROID_DIR="$ROOT/android"
SDK="${ANDROID_SDK_ROOT:-${ANDROID_HOME:-$HOME/Android/Sdk}}"
ADB="$SDK/platform-tools/adb"
EMULATOR="$SDK/emulator/emulator"

AVD=""
VARIANT="Debug"
for arg in "$@"; do
    case "$arg" in
        --avd) AVD="__next__" ;;
        --release) VARIANT="Release" ;;
        *)
            if [[ "$AVD" == "__next__" ]]; then AVD="$arg"; fi
            ;;
    esac
done
if [[ "$AVD" == "__next__" ]]; then
    echo "error: --avd needs an AVD name (see: $EMULATOR -list-avds)" >&2
    exit 1
fi

export ANDROID_HOME="$SDK"
export ANDROID_SDK_ROOT="$SDK"
cd "$ANDROID_DIR"

TASK=":app:assemble$VARIANT"
echo "==> $TASK"
./gradlew "$TASK" --console=plain

APK="$ANDROID_DIR/app/build/outputs/apk/${VARIANT,,}/app-${VARIANT,,}.apk"
if [[ ! -f "$APK" ]]; then
    echo "error: expected APK at $APK" >&2
    exit 1
fi

online_device() {
    "$ADB" devices | awk 'NR > 1 && $2 == "device" { print $1; exit }'
}

DEVICE="$(online_device || true)"
if [[ -z "$DEVICE" && -n "$AVD" ]]; then
    echo "==> booting emulator $AVD"
    "$EMULATOR" -avd "$AVD" -no-snapshot -gpu swiftshader_indirect >/tmp/opencode/scx2-emulator.log 2>&1 &
    "$ADB" wait-for-device
    for _ in $(seq 1 120); do
        if [[ "$("$ADB" shell getprop sys.boot_completed 2>/dev/null | tr -d '\r')" == "1" ]]; then
            break
        fi
        sleep 2
    done
    DEVICE="$(online_device || true)"
fi

if [[ -z "$DEVICE" ]]; then
    echo "error: no Android device is online." >&2
    echo "       plug in a phone with USB debugging, or run: android/run.sh --avd <name>" >&2
    "$ADB" devices >&2 || true
    exit 1
fi

echo "==> installing on $DEVICE"
"$ADB" -s "$DEVICE" install -r "$APK"
"$ADB" -s "$DEVICE" shell am force-stop com.scx2.amp
"$ADB" -s "$DEVICE" shell am start -n com.scx2.amp/.MainActivity
echo "==> launched. Logs: $ADB -s $DEVICE logcat -s scx2"
