#!/usr/bin/env bash
# Run the stock Wear OS reference app (docs/wearos-reference) on one emulator
# profile and capture initial and scrolled screenshots, dumps and measurements.
# Boot, AVD and capture steps follow scripts/verify-wear-product-carrier.sh.
# Usage: wear-reference-run.sh OUT_DIR APK wearos_large_round|wearos_square
set -euo pipefail
out=$(realpath -m "$1")
apk=$(realpath "$2")
device=$3
case "$device" in wearos_large_round|wearos_square) ;; *) exit 2 ;; esac
pkg=com.wawona.wearreference
test -s "$apk"
test -e /dev/kvm
if [ ! -r /dev/kvm ] || [ ! -w /dev/kvm ]; then
  sudo setfacl -m "u:$(id -un):rw" /dev/kvm
fi
sdk="$ANDROID_HOME"
sdkmanager="$sdk/cmdline-tools/latest/bin/sdkmanager"
avdmanager="$sdk/cmdline-tools/latest/bin/avdmanager"
image='system-images;android-36;android-wear-signed;x86_64'
"$sdkmanager" --install emulator platform-tools "$image" > /dev/null
export PATH="$sdk/platform-tools:$PATH"
export ANDROID_USER_HOME="$RUNNER_TEMP/wear-reference"
export ANDROID_EMULATOR_HOME="$ANDROID_USER_HOME"
export ANDROID_AVD_HOME="$ANDROID_USER_HOME/avd"
unset ANDROID_SDK_HOME || true
mkdir -p "$ANDROID_AVD_HOME"
adb kill-server || true
adb start-server
export ANDROID_SERIAL=emulator-5554
run="$out/runtime-$device"
mkdir -p "$run"
printf '%s\n' "$device" > "$run/device-profile.txt"
name="wear-reference-$device"
printf 'no\n' | "$avdmanager" create avd --force --name "$name" --package "$image" --device "$device" -p "$ANDROID_AVD_HOME/$name.avd"
"$sdk/emulator/emulator" -avd "$name" -port 5554 -no-window -no-audio -no-snapshot -gpu swiftshader_indirect > "$run/emulator.log" 2>&1 &
pid=$!
cleanup() {
  local rc=$?
  adb logcat -d -v threadtime > "$run/logcat.txt" 2>&1 || true
  adb emu kill >/dev/null 2>&1 || true
  kill "$pid" 2>/dev/null || true
  wait "$pid" 2>/dev/null || true
  adb kill-server >/dev/null 2>&1 || true
  "$avdmanager" delete avd --name "$name" >/dev/null 2>&1 || true
  exit "$rc"
}
trap cleanup EXIT
for n in $(seq 1 180); do
  kill -0 "$pid" 2>/dev/null || { echo 'emulator exited before boot' >&2; exit 1; }
  if [ "$(adb get-state 2>/dev/null || true)" = device ] &&
      [ "$(adb shell getprop sys.boot_completed 2>/dev/null | tr -d '\r')" = 1 ]; then break; fi
  sleep 2
done
test "$(adb shell getprop sys.boot_completed | tr -d '\r')" = 1
adb shell wm size > "$run/wm-size.txt"
adb shell wm density > "$run/wm-density.txt"
adb shell am get-config > "$run/device-configuration.txt"
case "$device" in
  wearos_large_round) grep -E -- "-round(-|$)" "$run/device-configuration.txt" ;;
  wearos_square) grep -E -- "-notround(-|$)" "$run/device-configuration.txt" ;;
esac
adb install -r "$apk" | tee "$run/install.txt"
grep -Fq Success "$run/install.txt"
sleep 20
adb shell input keyevent KEYCODE_WAKEUP
observe() {
  adb shell uiautomator dump /data/local/tmp/wear-reference.xml >/dev/null 2>&1 &&
  adb exec-out cat /data/local/tmp/wear-reference.xml > "$1" &&
  grep -Fq "ref-title" "$1"
}
ready=0
for n in $(seq 1 10); do
  adb shell am start -W -n "$pkg/.MainActivity" > "$run/start-$n.txt" 2>&1 || true
  sleep 3
  if observe "$run/initial.xml"; then ready=1; break; fi
done
test "$ready" -eq 1
sleep 2
observe "$run/initial.xml"
adb exec-out screencap -p > "$run/initial.png"
read -r sw sh < <(sed -n 's/.*\(Override\|Physical\) size: *\([0-9]*\)x\([0-9]*\).*/\2 \3/p' "$run/wm-size.txt" | tail -1)
adb shell input swipe $((sw / 2)) $((sh * 72 / 100)) $((sw / 2)) $((sh * 32 / 100)) 700
sleep 2
adb shell uiautomator dump /data/local/tmp/wear-reference.xml >/dev/null 2>&1
adb exec-out cat /data/local/tmp/wear-reference.xml > "$run/scrolled.xml"
adb exec-out screencap -p > "$run/scrolled.png"
# Scroll to the end so the last rows and the full EdgeButton are captured.
for n in 1 2 3; do
  adb shell input swipe $((sw / 2)) $((sh * 80 / 100)) $((sw / 2)) $((sh * 20 / 100)) 400
  sleep 1
done
sleep 1
adb shell uiautomator dump /data/local/tmp/wear-reference.xml >/dev/null 2>&1
adb exec-out cat /data/local/tmp/wear-reference.xml > "$run/end.xml"
adb exec-out screencap -p > "$run/end.png"
# Both measurements always print, so a failure still leaves its numbers in the log.
rc=0
python3 "$(dirname "$0")/wear_reference_measure.py" "$run/wm-size.txt" "$run/wm-density.txt" \
  "$run/initial.xml" "$run/initial.png" "$run/scrolled.xml" "$run/scrolled.png" > "$run/measure.json" || rc=1
cat "$run/measure.json"
python3 "$(dirname "$0")/wear_reference_measure.py" --edge-at-end "$run/wm-size.txt" "$run/wm-density.txt" \
  "$run/initial.xml" "$run/initial.png" "$run/end.xml" "$run/end.png" > "$run/measure-end.json" || rc=1
cat "$run/measure-end.json"
test "$rc" = 0
