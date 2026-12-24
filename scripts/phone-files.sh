#!/bin/sh
# SPDX-License-Identifier: GPL-2.0-or-later
#
# Downloads the fonts and instruments that the phone apps bring along, into apps/shared.
set -eu
cd "$(dirname "$0")/.."
mkdir -p apps/shared
cd apps/shared

fetch() { # name, sha256, address
    if [ -f "$1" ] && echo "$2  $1" | shasum -a 256 -c - >/dev/null 2>&1; then
        return
    fi
    curl -fsSL --retry 3 -o "$1.part" "$3"
    echo "$2  $1.part" | shasum -a 256 -c - >/dev/null
    mv "$1.part" "$1"
}

raw=https://raw.githubusercontent.com
fetch BIZUDGothic-Regular.ttf 709fcd41e3209fb765da750472f55ccdf925653e9fa7e1eb007cb65c8f749c75 \
    "$raw/google/fonts/main/ofl/bizudgothic/BIZUDGothic-Regular.ttf"
fetch BIZUDGothic-OFL.txt e753d7155d53c747d037a445e584c8ecfca6dd79846db610417e282a736b28bc \
    "$raw/google/fonts/main/ofl/bizudgothic/OFL.txt"
fetch NotoSansSC-Regular.otf faa6c9df652116dde789d351359f3d7e5d2285a2b2a1f04a2d7244df706d5ea9 \
    "$raw/notofonts/noto-cjk/main/Sans/SubsetOTF/SC/NotoSansSC-Regular.otf"
fetch NotoSansSC-OFL.txt 6a73f9541c2de74158c0e7cf6b0a58ef774f5a780bf191f2d7ec9cc53efe2bf2 \
    "$raw/notofonts/noto-cjk/main/Sans/LICENSE"
fetch timgm6mb.tar.gz af8f3a00e416dfb262bcaa904a1c84df04a51b72bbc1313aed012bc754bdf99b \
    "https://deb.debian.org/debian/pool/main/t/timgm6mb-soundfont/timgm6mb-soundfont_1.3.orig.tar.gz"
tar -xzof timgm6mb.tar.gz --strip-components=1 timgm6mb-soundfont_1.3/TimGM6mb.sf2
