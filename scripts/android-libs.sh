#!/bin/sh
# Builds the Rust library for Android and generates its Kotlin bindings.
set -eu
cd "$(dirname "$0")/.."
OUT=android/app/src/main
# OpenSSL (for encryption) is built from source and looks for these.
export ANDROID_NDK_ROOT="${ANDROID_NDK_ROOT:-$ANDROID_NDK_HOME}"
export PATH="$ANDROID_NDK_ROOT/toolchains/llvm/prebuilt/linux-x86_64/bin:$PATH"
# Run scripts/android-tesseract.sh first.
for PAIR in arm64-v8a:AARCH64 x86_64:X86_64; do
    ABI=${PAIR%:*}
    env "CARGO_TARGET_${PAIR#*:}_LINUX_ANDROID_RUSTFLAGS=-L $PWD/$OUT/jniLibs/$ABI" \
        cargo ndk -t "$ABI" --platform 26 -o "$OUT/jniLibs" build --release -p charted-ffi --features libtess
done
cargo run -p charted-ffi --bin uniffi-bindgen -- generate \
    --library target/aarch64-linux-android/release/libcharted_ffi.so \
    --language kotlin --out-dir "$OUT/kotlin"
