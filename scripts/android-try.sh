#!/bin/sh
# SPDX-License-Identifier: GPL-2.0-or-later
#
# Plays the demo game in an Android emulator and takes pictures: android-try.sh <apk> <folder>
set -eu
apk=$1
out=$2
app=io.github.itscheney.nscript
image="system-images;android-34;default;x86_64"
mkdir -p "$out"
# Its two tools do not agree on where to look by themselves.
export ANDROID_AVD_HOME="${ANDROID_AVD_HOME:-$HOME/.android/avd}"
mkdir -p "$ANDROID_AVD_HOME"
tools=$ANDROID_HOME/cmdline-tools/latest/bin
[ -w /dev/kvm ] || sudo chmod 666 /dev/kvm
yes | "$tools/sdkmanager" --install "$image" emulator platform-tools >/dev/null
echo no | "$tools/avdmanager" create avd --force -n try -k "$image" -d pixel_6 >/dev/null
adb=$ANDROID_HOME/platform-tools/adb
"$ANDROID_HOME/emulator/emulator" -avd try -no-window -no-audio -no-boot-anim -no-snapshot \
    -gpu swiftshader_indirect >"$out/emulator.txt" 2>&1 &
emulator=$!
trap 'timeout 20 "$adb" logcat -d >"$out/log.txt" || true; kill $emulator || true; "$adb" kill-server || true' EXIT
timeout 300 "$adb" wait-for-device shell 'while [ "$(getprop sys.boot_completed)" != 1 ]; do sleep 1; done'

picture() {
    "$adb" exec-out screencap -p >"$out/$1.png"
}
"$adb" install -r "$apk"
"$adb" shell settings put system accelerometer_rotation 0
"$adb" shell settings put secure immersive_mode_confirmations confirmed
"$adb" shell am start -W -n $app/.MainActivity
sleep 6
picture 1-empty
"$adb" shell am force-stop $app
games=/sdcard/Android/data/$app/files/games
"$adb" shell mkdir -p $games/demo
"$adb" push "$(dirname "$0")/../apps/demo/0.utf" $games/demo/0.utf
"$adb" shell am start -W -n $app/.MainActivity
sleep 4
picture 2-library
"$adb" shell am force-stop $app
"$adb" shell am start -W -n $app/.MainActivity --es open demo
sleep 10
picture 3-title
# The screen is 1080 wide and the game 640.
"$adb" shell input tap 540 580
sleep 4
picture 4-story
"$adb" shell input tap 540 300
sleep 3
picture 5-next
"$adb" shell settings put system user_rotation 1
sleep 5
picture 6-sideways
"$adb" shell input keyevent KEYCODE_BACK
sleep 3
picture 7-menu
"$adb" shell input keyevent KEYCODE_HOME
sleep 3
"$adb" shell settings put system user_rotation 0
"$adb" shell am force-stop $app
"$adb" shell am start -W -n $app/.MainActivity
sleep 5
picture 8-continue
for language in zh-CN ja-JP; do
    "$adb" shell cmd locale set-app-locales $app --locales $language
    "$adb" shell am force-stop $app
    "$adb" shell am start -W -n $app/.MainActivity
    sleep 5
    picture 9-library-$language
    "$adb" shell input tap 1005 213
    sleep 3
    picture 9-settings-$language
done
"$adb" shell pidof $app
"$adb" shell ls -R "/sdcard/Android/data/$app/files"
if "$adb" logcat -d | grep -E "FATAL EXCEPTION|Fatal signal" -A20; then
    exit 1
fi
