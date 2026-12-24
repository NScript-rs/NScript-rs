#!/bin/sh
# SPDX-License-Identifier: GPL-2.0-or-later
#
# Builds the engine for the Android app and puts it where Gradle finds it.
# ANDROID_NDK_ROOT is the folder of the NDK. Arguments: arm64-v8a (the default), x86_64.
set -eu
cd "$(dirname "$0")/.."
tools=$(echo "$ANDROID_NDK_ROOT"/toolchains/llvm/prebuilt/*/bin)
# The oldest Android that the app runs on.
api=28

for abi in "${@:-arm64-v8a}"; do
    case $abi in
        arm64-v8a) arch=aarch64 ;;
        x86_64) arch=x86_64 ;;
        *) echo "unknown processor: $abi" >&2; exit 1 ;;
    esac
    target=$arch-linux-android
    upper=$(echo "$arch" | tr '[:lower:]' '[:upper:]')
    env "CC_${arch}_linux_android=$tools/$target$api-clang" \
        "AR_${arch}_linux_android=$tools/llvm-ar" \
        "CARGO_TARGET_${upper}_LINUX_ANDROID_LINKER=$tools/$target$api-clang" \
        cargo build --release -p nscript-mobile --target "$target"
    out=apps/android/app/src/main/jniLibs/$abi
    mkdir -p "$out"
    "$tools/llvm-strip" -o "$out/libnscript_mobile.so" \
        "${CARGO_TARGET_DIR:-target}/$target/release/libnscript_mobile.so"
done
