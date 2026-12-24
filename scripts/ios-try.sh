#!/bin/sh
# SPDX-License-Identifier: GPL-2.0-or-later
#
# Opens the demo game in an iPhone simulator and takes pictures: ios-try.sh <app> <folder>
set -eu
app=$1
out=$2
id=io.github.itscheney.nscript
mkdir -p "$out"
device=$(xcrun simctl list devices available | sed -n 's/^ *iPhone 1[67][^(]*(\([0-9A-F-]*\)).*/\1/p' | head -1)
xcrun simctl boot "$device"
xcrun simctl bootstatus "$device" -b >/dev/null
xcrun simctl install "$device" "$app"

show() { # name, seconds, arguments
    name=$1
    seconds=$2
    shift 2
    xcrun simctl terminate "$device" $id 2>/dev/null || true
    xcrun simctl launch --stdout="$PWD/$out/$name.txt" --stderr="$PWD/$out/$name.txt" "$device" $id "$@"
    sleep "$seconds"
    xcrun simctl io "$device" screenshot "$out/$name.png"
    # It must still run.
    xcrun simctl spawn "$device" launchctl list | grep -q $id
}
show 1-empty 10
data=$(xcrun simctl get_app_container "$device" $id data)
mkdir -p "$data/Documents/demo"
cp "$(dirname "$0")/../apps/demo/0.utf" "$data/Documents/demo"
show 2-library 6
show 3-title 12 -open demo
show 4-settings 5 -screen settings
show 5-add 5 -screen add
xcrun simctl ui "$device" appearance dark
show 6-dark 5
find "$data/Documents" "$data/Library/Application Support" -type f
