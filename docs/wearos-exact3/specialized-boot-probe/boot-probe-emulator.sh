#!/usr/bin/env bash
# Same official x86_64 Wear emulator provisioning as existing #265 proof.
# Run native diagnostic executables only, never install, sign, or build APK.
set -euo pipefail
out=$(realpath "$1"); testscript=$(realpath "$2"); runtime="$out/emulator"
mkdir -p "$runtime"
test -e /dev/kvm
if [ ! -r /dev/kvm ] || [ ! -w /dev/kvm ]; then
  command -v setfacl >/dev/null
  sudo setfacl -m "u:$(id -un):rw" /dev/kvm
fi
test -r /dev/kvm && test -w /dev/kvm
sdk="$ANDROID_HOME"
sdkmanager="$sdk/cmdline-tools/latest/bin/sdkmanager"
avdmanager="$sdk/cmdline-tools/latest/bin/avdmanager"
image='system-images;android-36;android-wear-signed;x86_64'
"$sdkmanager" --install emulator platform-tools "$image"
export PATH="$sdk/platform-tools:$PATH"
export ANDROID_USER_HOME="$RUNNER_TEMP/wawona-specialized-boot-probe"
export ANDROID_EMULATOR_HOME="$ANDROID_USER_HOME"
export ANDROID_AVD_HOME="$ANDROID_USER_HOME/avd"
unset ANDROID_SDK_HOME || true
umask 077
mkdir -p "$ANDROID_AVD_HOME"
adb kill-server || true
adb keygen "$ANDROID_USER_HOME/adbkey"
chmod 600 "$ANDROID_USER_HOME/adbkey"
export ADB_VENDOR_KEYS="$ANDROID_USER_HOME/adbkey"
adb start-server
export ANDROID_SERIAL=emulator-5554
"$sdk/emulator/emulator" -accel-check | tee "$runtime/acceleration.txt"
"$avdmanager" list device > "$runtime/devices.txt"
grep -F '"wearos_large_round"' "$runtime/devices.txt"
name=exact-specialized-native-boot-probe
printf 'no\n' | "$avdmanager" create avd --force --name "$name" --package "$image" --device wearos_large_round -p "$ANDROID_AVD_HOME/$name.avd"
"$sdk/emulator/emulator" -avd "$name" -port 5554 -no-window -no-audio -no-snapshot -gpu swiftshader_indirect > "$runtime/emulator.log" 2>&1 &
pid=$!
cleanup() {
 local rc=$?
 adb logcat -b crash -d -v threadtime > "$runtime/crash.log" 2>&1 || true
 adb emu kill >/dev/null 2>&1 || true
 kill "$pid" 2>/dev/null || true
 wait "$pid" 2>/dev/null || true
 adb kill-server >/dev/null 2>&1 || true
 rm -f "$ANDROID_USER_HOME/adbkey" "$ANDROID_USER_HOME/adbkey.pub"
 "$avdmanager" delete avd --name "$name" >/dev/null 2>&1 || true
 exit "$rc"
}
trap cleanup EXIT
for n in $(seq 1 180); do
  kill -0 "$pid" 2>/dev/null || { echo 'emulator exited before boot' >&2; exit 1; }
  if [ "$(adb get-state 2>/dev/null || true)" = device ] && [ "$(adb shell getprop sys.boot_completed 2>/dev/null | tr -d '\r')" = 1 ]; then break; fi
  sleep 2
done
adb devices -l > "$runtime/adb-devices.txt"
test "$(adb get-state 2>/dev/null || true)" = device
test "$(adb shell getprop sys.boot_completed | tr -d '\r')" = 1
test "$(adb shell getprop ro.product.cpu.abi | tr -d '\r')" = x86_64
adb shell pm list features > "$runtime/features.txt"
grep -Fq 'android.hardware.type.watch' "$runtime/features.txt"
adb shell wm size > "$runtime/wm-size.txt"
adb shell wm density > "$runtime/wm-density.txt"
adb shell am get-config > "$runtime/device-configuration.txt"
grep -E -- "-round(-|$)" "$runtime/device-configuration.txt"
bash "$testscript" "$out" "$ANDROID_SERIAL"
