#!/usr/bin/env bash
# Genuine signed Wawona product runtime. Carrier and stock modes share one
# emulator, action and capture harness; stock mode proves actual native AX.
# No mode initiates a Wayland session.
set -euo pipefail
proof=$(realpath "$1")
mode=${2:-carrier}
case "$mode" in carrier) apk="$proof/wawona-wear-carrier.apk"; suffix=carrier-only ;; stock) apk="$proof/wawona-wear-stock-native.apk"; suffix=stock-product ;; *) exit 2 ;; esac
pkg=$(cat "$proof/package.txt")
test -s "$apk"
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
export ANDROID_USER_HOME="$RUNNER_TEMP/wawona-carrier-wear"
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
mkdir -p "$proof/runtime"
"$sdk/emulator/emulator" -accel-check | tee "$proof/runtime/acceleration.txt"
"$avdmanager" list device > "$proof/runtime/devices.txt"
device=$(sed -n 's/.*or "\([^"]*wear[^"]*round[^"]*\)".*/\1/p' "$proof/runtime/devices.txt" | LC_ALL=C sort -u | head -1)
test -n "$device"
printf '%s\n' "$device" > "$proof/runtime/device-profile.txt"
name="actual-wawona-wear-$mode"
printf 'no\n' | "$avdmanager" create avd --force --name "$name" --package "$image" --device "$device" -p "$ANDROID_AVD_HOME/$name.avd"
"$sdk/emulator/emulator" -avd "$name" -port 5554 -no-window -no-audio -no-snapshot -gpu swiftshader_indirect > "$proof/runtime/emulator.log" 2>&1 &
pid=$!
cleanup() {
  adb logcat -b crash -d -v threadtime > "$proof/runtime/crash.log" 2>&1 || true
  adb logcat -d -s ExactWearStock:I > "$proof/runtime/stock-mount-log.txt" 2>&1 || true
  adb shell dumpsys activity exit-info "$pkg" > "$proof/runtime/exit-info.txt" 2>&1 || true
  adb emu kill >/dev/null 2>&1 || true
  kill "$pid" 2>/dev/null || true
  wait "$pid" 2>/dev/null || true
  adb kill-server >/dev/null 2>&1 || true
  rm -f "$ANDROID_USER_HOME/adbkey" "$ANDROID_USER_HOME/adbkey.pub"
  "$avdmanager" delete avd --name "$name" >/dev/null 2>&1 || true
}
trap cleanup EXIT
for n in $(seq 1 180); do
  kill -0 "$pid" 2>/dev/null || { echo 'emulator exited before boot' >&2; exit 1; }
  if [ "$(adb get-state 2>/dev/null || true)" = device ] &&
      [ "$(adb shell getprop sys.boot_completed 2>/dev/null | tr -d '\r')" = 1 ]; then break; fi
  sleep 2
done
adb devices -l > "$proof/runtime/adb-devices.txt"
test "$(adb get-state 2>/dev/null || true)" = device
test "$(adb shell getprop sys.boot_completed | tr -d '\r')" = 1
test "$(adb shell getprop ro.product.cpu.abi | tr -d '\r')" = x86_64
adb shell pm list features > "$proof/runtime/features.txt"
grep -Fq 'android.hardware.type.watch' "$proof/runtime/features.txt"
adb shell wm size > "$proof/runtime/wm-size.txt"
adb shell wm density > "$proof/runtime/wm-density.txt"
adb install -r "$apk" | tee "$proof/runtime/install.txt"
grep -Fq Success "$proof/runtime/install.txt"
sleep 25
adb shell input keyevent KEYCODE_WAKEUP
observe() {
  local out=$1
  adb shell uiautomator dump /data/local/tmp/wawona-proof.xml >/dev/null 2>&1 &&
  adb exec-out cat /data/local/tmp/wawona-proof.xml > "$out" &&
  adb shell dumpsys activity activities > "$out.activities" &&
  grep -E 'topResumedActivity|ResumedActivity' "$out.activities" | grep -F "$pkg" >/dev/null
}
target() {
  python3 - "$1" "$2" "$pkg" <<'PY'
import re, sys, xml.etree.ElementTree as ET
path, token, pkg=sys.argv[1:]
tree=ET.parse(path)
parents={child:parent for parent in tree.iter() for child in parent}
for n in tree.iter("node"):
    rid=n.get("resource-id","")
    if n.get("package")!=pkg or not rid.startswith(pkg+":id/"+token):
        continue
    owner=n
    while owner is not None and (owner.get("clickable")!="true" or owner.get("enabled")!="true"):
        owner=parents.get(owner)
    if owner is None or owner.get("package")!=pkg:
        continue
    nums=re.findall(r"-?\d+",owner.get("bounds",""))
    if len(nums)!=4: continue
    l,t,r,b=map(int,nums)
    if r<=l or b<=t: continue
    print((l+r)//2,(t+b)//2)
    sys.exit(0)
sys.exit(1)
PY
}
machine_target() {
  if [ "$mode" = carrier ]; then target "$1" 'wwn.machines.row.'; return; fi
  # Compose stock Material button accessibility, not a Canvas virtual row.
  python3 - "$1" "$pkg" <<'PY'
import re,sys,xml.etree.ElementTree as ET
path,pkg=sys.argv[1:]
tree=ET.parse(path)
rows=[n for n in tree.iter("node") if n.get("package")==pkg]
assert not any(n.get("resource-id","").startswith(pkg+":id/wwn.machines.row.") for n in rows), "duplicate Canvas machine row under native lease"
for n in rows:
    if n.get("class")!="android.widget.Button" or n.get("clickable")!="true" or n.get("enabled")!="true": continue
    desc=n.get("content-desc","") or n.get("text","")
    if "," not in desc: continue
    b=list(map(int,re.findall(r"-?\d+", n.get("bounds",""))))
    if len(b)!=4 or b[2]<=b[0] or b[3]<=b[1]: continue
    print((b[0]+b[2])//2,(b[1]+b[3])//2)
    sys.exit(0)
sys.exit(1)
PY
}
ready=0
for n in $(seq 1 10); do
  adb shell am start -W -n "$pkg/exact.android.ExactActivity" > "$proof/runtime/start-$n.txt" 2>&1 || true
  sleep 3
  if observe "$proof/runtime/machines.xml"; then
    adb exec-out screencap -p > "$proof/runtime/initial-observed-$suffix.png"
    if machine_target "$proof/runtime/machines.xml" > "$proof/runtime/row-tap.txt"; then ready=1; break; fi
  fi
done
test "$ready" -eq 1
if [ "$mode" = stock ]; then
  adb logcat -d -s ExactWearStock:I > "$proof/runtime/initial-stock-mount.txt"
  grep -F "Native catalog mounted" "$proof/runtime/initial-stock-mount.txt"
fi
adb exec-out screencap -p > "$proof/runtime/machines-$suffix.png"
read -r x y < "$proof/runtime/row-tap.txt"
adb shell input tap "$x" "$y"
sleep 2
ready=0
for n in $(seq 1 8); do
  if observe "$proof/runtime/detail.xml" && grep -Fq 'detail-back' "$proof/runtime/detail.xml"; then ready=1; break; fi
  sleep 2
done
test "$ready" -eq 1
adb exec-out screencap -p > "$proof/runtime/detail-$suffix.png"
if grep -Fq 'inspector-start' "$proof/runtime/detail.xml"; then
  echo 'Unexpected visible start action on default-deny wearable' >&2
  exit 1
fi
adb shell input keyevent KEYCODE_BACK
ready=0
for n in $(seq 1 8); do
  if observe "$proof/runtime/return.xml" && machine_target "$proof/runtime/return.xml" >/dev/null; then ready=1; break; fi
  sleep 2
done
test "$ready" -eq 1
adb exec-out screencap -p > "$proof/runtime/return-$suffix.png"
target "$proof/runtime/return.xml" watch-actions-open > "$proof/runtime/options-tap.txt"
read -r x y < "$proof/runtime/options-tap.txt"
adb shell input tap "$x" "$y"
ready=0
for n in $(seq 1 8); do
  if observe "$proof/runtime/options.xml" && target "$proof/runtime/options.xml" watch-settings-open > "$proof/runtime/settings-tap.txt"; then ready=1; break; fi
  sleep 2
done
test "$ready" -eq 1
adb exec-out screencap -p > "$proof/runtime/options-$suffix.png"
read -r x y < "$proof/runtime/settings-tap.txt"
adb shell input tap "$x" "$y"
ready=0
for n in $(seq 1 8); do
  if observe "$proof/runtime/settings.xml" && grep -Fiq "settings" "$proof/runtime/settings.xml" && grep -Fiq "display" "$proof/runtime/settings.xml"; then ready=1; break; fi
  sleep 2
done
test "$ready" -eq 1
adb exec-out screencap -p > "$proof/runtime/settings-$suffix.png"
sha256sum "$proof/runtime/"*.png "$proof/runtime/"*.xml > "$proof/runtime/capture-sha256.txt"
if [ "$mode" = stock ]; then
  echo 'Actual canonical Wawona stock M3 machine catalog mounted with native AX button and no duplicate Canvas machine rows; real tap/detail/back/options/settings. Stock paint only qualified on admitted machine rows; other views may retain Canvas; contour not qualified; backend readiness not asserted.' > "$proof/status.txt"
else
  echo 'Actual canonical Wawona carrier launched; real AX-derived row and options taps, detail/back/settings verified. Canvas carrier baseline only; stock native M3 row mount not yet run. Backend readiness not asserted.' > "$proof/status.txt"
fi
