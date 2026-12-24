#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-2.0-or-later
#
# Starts the demo game in a window and takes a picture: desktop-try.sh <program> <folder>
set -eu
program=$1
out=$2
mkdir -p "$out"
"$program" "$(dirname "$0")/../apps/demo" 2>"$out/log.txt" &
player=$!
sleep 10
case $(uname) in
Linux) import -window root "$out/window.png" ;;
Darwin) screencapture -x "$out/window.png" ;;
*)
    powershell -Command "Add-Type -AssemblyName System.Windows.Forms, System.Drawing
        \$size = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
        \$picture = New-Object System.Drawing.Bitmap \$size.Width, \$size.Height
        [System.Drawing.Graphics]::FromImage(\$picture).CopyFromScreen(0, 0, 0, 0, \$picture.Size)
        \$picture.Save('$out/window.png')"
    ;;
esac
cat "$out/log.txt"
# Fails if the program has ended by itself.
kill $player
