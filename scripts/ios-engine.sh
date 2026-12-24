#!/bin/sh
# SPDX-License-Identifier: GPL-2.0-or-later
#
# Builds the engine for the iPhone app, on a Mac with Xcode, as apps/ios/Engine.xcframework.
set -eu
cd "$(dirname "$0")/.."
export IPHONEOS_DEPLOYMENT_TARGET=17.0
export CFLAGS_aarch64_apple_ios="-include $PWD/scripts/ios-lua.h"
export CFLAGS_aarch64_apple_ios_sim=$CFLAGS_aarch64_apple_ios
libraries=
headers=$(mktemp -d)
cp crates/mobile/include/nscript.h "$headers"
printf 'module NScriptEngine {\n    header "nscript.h"\n    export *\n}\n' >"$headers/module.modulemap"
for target in aarch64-apple-ios aarch64-apple-ios-sim; do
    cargo rustc --release -p nscript-mobile --lib --crate-type staticlib --target $target
    library=${CARGO_TARGET_DIR:-target}/$target/release/libnscript_mobile.a
    libraries="$libraries -library $library -headers $headers"
done
rm -rf apps/ios/Engine.xcframework
# Without quotes, because it is a list of arguments.
xcodebuild -create-xcframework $libraries -output apps/ios/Engine.xcframework
