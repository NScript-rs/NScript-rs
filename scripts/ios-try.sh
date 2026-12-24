#!/bin/sh
# SPDX-License-Identifier: GPL-2.0-or-later
#
# Plays the demo game in an iPhone simulator and takes pictures: ios-try.sh <app> <folder>
# The tests of the app do the playing. Build them before, in apps/ios:
#   xcodebuild -project NScript.xcodeproj -scheme NScript -configuration Release -derivedDataPath build \
#       -destination "generic/platform=iOS Simulator" build-for-testing
set -eu
app=$1
out=$2
id=io.github.itscheney.nscript
mkdir -p "$out"
device=$(xcrun simctl list devices available | sed -n 's/^ *iPhone 1[67][^(]*(\([0-9A-F-]*\)).*/\1/p' | sed -n 1p)
xcrun simctl boot "$device"
xcrun simctl bootstatus "$device" -b >/dev/null
xcrun simctl install "$device" "$app"

xcrun simctl launch "$device" $id
sleep 5
data=$(xcrun simctl get_app_container "$device" $id data)
mkdir -p "$data/Documents/demo"
cp "$(dirname "$0")/../apps/demo/0.utf" "$data/Documents/demo"
result=0
TEST_RUNNER_PICTURES=$PWD/$out xcodebuild -quiet -project apps/ios/NScript.xcodeproj -scheme NScript \
    -configuration Release -destination "id=$device" -derivedDataPath apps/ios/build \
    test-without-building || result=$?
find "$data/Documents" "$data/Library/Application Support" -type f || true
cp "$HOME"/Library/Logs/DiagnosticReports/NScript* "$out" 2>/dev/null || true
exit $result
