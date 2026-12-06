#!/usr/bin/env bash
# Build the scx2 Rust core for Android and generate the UniFFI Kotlin binding.
#
# Usage:
#   android/build-rust.sh <kotlin-output-dir> <jni-libs-dir> [--debug]
#
# The Gradle app module calls this before preBuild. It is safe to run by hand;
# both output directories are recreated.
set -euo pipefail

BINDINGS_DIR="${1:?usage: build-rust.sh <kotlin-output-dir> <jni-libs-dir> [--debug]}"
JNI_DIR="${2:?usage: build-rust.sh <kotlin-output-dir> <jni-libs-dir> [--debug]}"
PROFILE_FLAG="--release"
if [[ "${3:-}" == "--debug" ]]; then
    PROFILE_FLAG=""
fi

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

export PATH="$HOME/.cargo/bin:$PATH"

# Locate the NDK. cargo-ndk understands ANDROID_NDK_HOME and the SDK layout.
if [[ -z "${ANDROID_NDK_HOME:-}" ]]; then
    SDK="${ANDROID_SDK_ROOT:-${ANDROID_HOME:-$HOME/Android/Sdk}}"
    if [[ -d "$SDK/ndk" ]]; then
        ANDROID_NDK_HOME="$(find "$SDK/ndk" -mindepth 1 -maxdepth 1 -type d | sort -V | tail -1)"
    fi
fi
if [[ -z "${ANDROID_NDK_HOME:-}" || ! -d "$ANDROID_NDK_HOME" ]]; then
    echo "error: Android NDK not found. Set ANDROID_NDK_HOME or install it under \$ANDROID_SDK_ROOT/ndk." >&2
    exit 1
fi
export ANDROID_NDK_HOME
export ANDROID_SDK_ROOT="${ANDROID_SDK_ROOT:-$(dirname "$(dirname "$ANDROID_NDK_HOME")")}"
export ANDROID_HOME="${ANDROID_HOME:-$ANDROID_SDK_ROOT}"

# Which Rust Android targets are installed? cargo-ndk fails the whole build if
# one is missing, so build only the ABIs we can actually produce.
INSTALLED=""
if command -v rustup >/dev/null 2>&1; then
    INSTALLED="$(rustup target list --installed 2>/dev/null || true)"
fi
want_target() {
    [[ -z "$INSTALLED" ]] || grep -qx "$1" <<<"$INSTALLED"
}

ABI_TARGETS=()
if want_target aarch64-linux-android; then
    ABI_TARGETS+=("arm64-v8a")
fi
if want_target x86_64-linux-android; then
    ABI_TARGETS+=("x86_64")
fi
if [[ ${#ABI_TARGETS[@]} -eq 0 ]]; then
    echo "error: no Rust Android targets installed." >&2
    echo "       rustup target add aarch64-linux-android x86_64-linux-android" >&2
    exit 1
fi

TARGET_ARGS=()
for abi in "${ABI_TARGETS[@]}"; do
    TARGET_ARGS+=(-t "$abi")
done

echo "==> building scx2 for ${ABI_TARGETS[*]}"
cargo ndk "${TARGET_ARGS[@]}" -o "$JNI_DIR" build --lib $PROFILE_FLAG \
    --no-default-features --features android

echo "==> building uniffi-bindgen"
cargo build --no-default-features --features uniffi-cli --bin uniffi-bindgen

echo "==> generating Kotlin bindings"
LIB="$JNI_DIR/${ABI_TARGETS[0]}/libscx2.so"
rm -rf "$BINDINGS_DIR"
mkdir -p "$BINDINGS_DIR"
target/debug/uniffi-bindgen generate \
    --library "$LIB" \
    --language kotlin \
    --out-dir "$BINDINGS_DIR" \
    --no-format

echo "==> done"
echo "    bindings: $BINDINGS_DIR"
echo "    libs:     $JNI_DIR"
