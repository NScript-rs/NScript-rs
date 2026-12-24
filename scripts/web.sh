#!/bin/sh
# SPDX-License-Identifier: GPL-2.0-or-later
#
# Builds the web version into target/web, which any web server can serve as it is. Needs the
# Rust target wasm32-wasip1 and wasi-sdk 25, in $WASI_SDK_PATH or /opt/wasi-sdk.
set -eu
cd "$(dirname "$0")/.."
: "${WASI_SDK_PATH:=/opt/wasi-sdk}"
export WASI_SDK_PATH
export CC_wasm32_wasip1="$PWD/crates/lua/wasi-clang"
export AR_wasm32_wasip1="$WASI_SDK_PATH/bin/llvm-ar"
export CARGO_TARGET_WASM32_WASIP1_RUSTFLAGS="-Ctarget-feature=+simd128 -Cstrip=symbols"
cargo build --release --target wasm32-wasip1 -p nscript-mobile
scripts/phone-files.sh

out=target/web
mkdir -p "$out/shared"
cp -R apps/web/. "$out"
cp LICENSE "$out/LICENSE.txt"
cp target/wasm32-wasip1/release/nscript_mobile.wasm "$out/nscript.wasm"
cp apps/shared/*.ttf apps/shared/*.otf apps/shared/*.sf2 apps/shared/*.txt "$out/shared"

# The service worker keeps these files and gets a new name for each build.
files="$(cd apps/web && find . -type f ! -name sw.js | LC_ALL=C sort) ./LICENSE.txt ./nscript.wasm"
build=$(cd "$out" && cat $files | shasum -a 256 | cut -c 1-16)
list="'./', $(printf "'%s', " $files)"
sed -e "s|^const BUILD = .*|const BUILD = 'nscript-$build';|" \
    -e "s|^const FILES = .*|const FILES = [$list];|" apps/web/sw.js >"$out/sw.js"
echo "$out: build $build"
