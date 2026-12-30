#!/usr/bin/env bash
# Genuine signed Wawona product runtime. Carrier and stock modes share one
# emulator, action and capture harness; stock mode proves actual native AX.
# No mode initiates a Wayland session.
set -euo pipefail
proof=$(realpath "$1")
mode=${2:-carrier}
requested_device=${3:-}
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
runtime="$proof/runtime"
if [ -n "$requested_device" ]; then
  case "$requested_device" in wearos_large_round|wearos_square) ;; *) exit 2 ;; esac
  runtime="$proof/runtime-$requested_device"
fi
mkdir -p "$runtime"
"$sdk/emulator/emulator" -accel-check | tee "$runtime/acceleration.txt"
"$avdmanager" list device > "$runtime/devices.txt"
if [ -n "$requested_device" ]; then
  device="$requested_device"
  grep -F "\"$device\"" "$runtime/devices.txt" >/dev/null
else
  device=$(sed -n 's/.*or "\([^"]*wear[^"]*round[^"]*\)".*/\1/p' "$runtime/devices.txt" | LC_ALL=C sort -u | head -1)
fi
test -n "$device"
printf '%s\n' "$device" > "$runtime/device-profile.txt"
name="actual-wawona-wear-$mode-$device"
printf 'no\n' | "$avdmanager" create avd --force --name "$name" --package "$image" --device "$device" -p "$ANDROID_AVD_HOME/$name.avd"
"$sdk/emulator/emulator" -avd "$name" -port 5554 -no-window -no-audio -no-snapshot -gpu swiftshader_indirect > "$runtime/emulator.log" 2>&1 &
pid=$!
cleanup() {
  local rc=$?
  adb logcat -b crash -d -v threadtime > "$runtime/crash.log" 2>&1 || true
  adb logcat -d -s ExactWearStock:I > "$runtime/stock-mount-log.txt" 2>&1 || true
  adb shell dumpsys activity exit-info "$pkg" > "$runtime/exit-info.txt" 2>&1 || true
  adb emu kill >/dev/null 2>&1 || true
  kill "$pid" 2>/dev/null || true
  wait "$pid" 2>/dev/null || true
  adb kill-server >/dev/null 2>&1 || true
  rm -f "$ANDROID_USER_HOME/adbkey" "$ANDROID_USER_HOME/adbkey.pub"
  "$avdmanager" delete avd --name "$name" >/dev/null 2>&1 || true
  if [ "$rc" -ne 0 ]; then
    echo "Actual Wear runtime failed on $device; retained foreground and native refusal evidence" >&2
    tail -40 "$runtime/stock-mount-log.txt" >&2 || true
    grep -E 'topResumedActivity|ResumedActivity' "$runtime/"*.activities | tail -8 >&2 || true
    tail -20 "$runtime/exit-info.txt" >&2 || true
  fi
  exit "$rc"
}
trap cleanup EXIT
for n in $(seq 1 180); do
  kill -0 "$pid" 2>/dev/null || { echo 'emulator exited before boot' >&2; exit 1; }
  if [ "$(adb get-state 2>/dev/null || true)" = device ] &&
      [ "$(adb shell getprop sys.boot_completed 2>/dev/null | tr -d '\r')" = 1 ]; then break; fi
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
if [ -n "$requested_device" ]; then
  case "$device" in wearos_large_round) grep -E -- "-round(-|$)" "$runtime/device-configuration.txt" ;; wearos_square) grep -E -- "-notround(-|$)" "$runtime/device-configuration.txt" ;; esac
fi
adb install -r "$apk" | tee "$runtime/install.txt"
grep -Fq Success "$runtime/install.txt"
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
# Role/label selector: the node a person or screen reader finds by its
# accessible name, whether Canvas (aria-label) or a stock Compose row.
labeled() {
  python3 - "$1" "$2" "$pkg" <<'PY'
import re, sys, xml.etree.ElementTree as ET
path, label, pkg=sys.argv[1:]
tree=ET.parse(path)
parents={child:parent for parent in tree.iter() for child in parent}
for n in tree.iter("node"):
    if n.get("package")!=pkg or (n.get("content-desc","") or n.get("text",""))!=label:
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
  adb shell am start -W -n "$pkg/exact.android.ExactActivity" > "$runtime/start-$n.txt" 2>&1 || true
  sleep 3
  if observe "$runtime/machines.xml"; then
    adb exec-out screencap -p > "$runtime/initial-observed-$suffix.png"
    if machine_target "$runtime/machines.xml" > "$runtime/row-tap.txt"; then ready=1; break; fi
  fi
done
test "$ready" -eq 1
if [ "$mode" = stock ]; then
  adb logcat -d -s ExactWearStock:I > "$runtime/initial-stock-mount.txt"
  grep -F "Native catalog mounted" "$runtime/initial-stock-mount.txt"
  python3 - "$runtime" "$pkg" <<'PY' | tee "$runtime/geometry.json"
import pathlib,re,sys,json,xml.etree.ElementTree as ET
out,pkg=sys.argv[1:]; d=pathlib.Path(out)
wm=(d/"wm-size.txt").read_text()
size=re.search(r"(?:Physical|Override) size:\s*(\d+)x(\d+)",wm)
assert size
width,height=map(int,size.groups())
nodes=[n for n in ET.parse(d/"machines.xml").iter("node") if n.get("package")==pkg]
root=next(n for n in nodes if n.get("resource-id")==pkg+":id/wawona-root")
bounds=list(map(int,re.findall(r"-?\d+",root.get("bounds",""))))
assert len(bounds)==4
native=[]
for n in nodes:
    if n.get("class")!="android.widget.Button" or n.get("clickable")!="true":continue
    label=n.get("content-desc","") or n.get("text","")
    b=list(map(int,re.findall(r"-?\d+",n.get("bounds",""))))
    if "," in label and len(b)==4:
        native.append({"label":label,"bounds":b,"widthPx":b[2]-b[0],"heightPx":b[3]-b[1]})
assert native
print(json.dumps({"profile":(d/"device-profile.txt").read_text().strip(),"physicalPx":[width,height],"rootBounds":bounds,"rootWidthRatio":(bounds[2]-bounds[0])/width,"nativeMachineRows":native},indent=2))
PY
fi
# Opt-in (WEAR_MEASURE_SCROLL=1): watch identity, one admitted native list,
# density and a real swipe, measured from the device. Default runs unchanged.
if [ "$mode" = stock ] && [ "${WEAR_MEASURE_SCROLL:-0}" = 1 ]; then
  test "$(grep -Fc 'Native catalog mounted' "$runtime/initial-stock-mount.txt")" -ge 1
  if grep -F 'Stock catalog refused' "$runtime/initial-stock-mount.txt"; then
    echo 'WEAR_IDENTITY_FAILURE native catalog refused at launch' >&2; exit 1
  fi
  # Stock two-button group under the title, found by accessible name. The
  # Wear-only machines menu closes the list and is reached by scrolling below.
  labeled "$runtime/machines.xml" "Search machines" > "$runtime/watch-search-target.txt"
  labeled "$runtime/machines.xml" "Settings" > "$runtime/watch-settings-target.txt"
  adb exec-out screencap -p > "$runtime/scroll-before-$suffix.png"
  # Stock TimeText along the top edge of the list screen (wear_chrome_check.py).
  python3 "$(dirname "$0")/wear_chrome_check.py" timetext "$runtime/machines.xml" "$runtime/scroll-before-$suffix.png" "$pkg" | tee "$runtime/timetext.json"
  read -r sw sh < <(sed -n 's/.*\(Override\|Physical\) size: *\([0-9]*\)x\([0-9]*\).*/\2 \3/p' "$runtime/wm-size.txt" | tail -1)
  test -n "$sw" && test -n "$sh"
  adb shell input swipe $((sw / 2)) $((sh * 72 / 100)) $((sw / 2)) $((sh * 32 / 100)) 700
  sleep 2
  observe "$runtime/scrolled.xml"
  adb exec-out screencap -p > "$runtime/scroll-after-$suffix.png"
  adb logcat -d -s ExactWearStock:I > "$runtime/row-transform.txt"
  # A full-screen round list can fit without overflow; --allow-fit accepts no
  # movement only when every row was fully visible before and after the swipe.
  # The Settings list below must scroll.
  python3 "$(dirname "$0")/wear_list_measure.py" --allow-fit "$pkg" "$runtime/wm-size.txt" "$runtime/wm-density.txt" \
    "$runtime/machines.xml" "$runtime/scrolled.xml" \
    "$runtime/scroll-before-$suffix.png" "$runtime/scroll-after-$suffix.png" "$runtime/row-transform.txt" > "$runtime/list-measure.json"
  cat "$runtime/list-measure.json"
  # Stock Wear OS structure (docs/wearos-reference/SPEC.md): the "Machines"
  # heading leads the list, Search / Settings are a group under it, the
  # machines menu is not in that group (stock has two buttons). Add Machine
  # is the list's closing native EdgeButton, checked at the list's end below.
  python3 - "$runtime/machines.xml" "$runtime/scrolled.xml" "$pkg" <<'PY' | tee "$runtime/stock-structure.json"
import json, re, sys, xml.etree.ElementTree as ET
first, second, pkg = sys.argv[1:]
def nodes(path):
    out = []
    for n in ET.parse(path).iter("node"):
        if n.get("package") != pkg: continue
        b = list(map(int, re.findall(r"-?\d+", n.get("bounds", ""))))
        if len(b) != 4 or b[2] <= b[0] or b[3] <= b[1]: continue
        out.append({"label": n.get("content-desc", "") or n.get("text", ""), "text": n.get("text", ""), "class": n.get("class", ""),
                    "clickable": n.get("clickable") == "true", "rid": n.get("resource-id", ""), "bounds": b})
    return out
def find(ns, label, button=None):
    for n in ns:
        if n["label"] == label and (button is None or (n["class"] == "android.widget.Button") == button):
            return n
    return None
a, b = nodes(first), nodes(second)
rows = [n for n in a if n["class"] == "android.widget.Button" and "," in n["label"]]
# The heading's own text, not the list container whose accessible name is also "Machines".
title = next((n for n in a if n["text"] == "Machines" and not n["clickable"] and "wawona-machines" not in n["rid"]), None)
actions = {l: find(a, l, button=True) for l in ("Search machines", "Settings")}
menu = find(a, "Machines menu", button=True)
add = [find(ns, "Add Machine") for ns in (a, b)]
report = {"title": title and title["bounds"], "actions": {k: v and v["bounds"] for k, v in actions.items()},
          "firstMachineTop": min(r["bounds"][1] for r in rows) if rows else None,
          "addMachine": {"initial": add[0] and add[0]["bounds"], "scrolled": add[1] and add[1]["bounds"]},
          "addIsNativeListRow": any(x and x["class"] == "android.widget.Button" and x["rid"] == "" for x in add)}
print(json.dumps(report, indent=2))
problems = []
if not title: problems.append("no Machines heading")
missing = [k for k, v in actions.items() if not v]
if missing: problems.append("missing stock action rows: " + ", ".join(missing))
if title and rows and title["bounds"][1] >= report["firstMachineTop"]: problems.append("heading is not above the machine rows")
for k, v in actions.items():
    if v and rows and v["bounds"][1] >= report["firstMachineTop"]: problems.append(f"{k} is not above the machine rows")
if menu and rows and menu["bounds"][1] < report["firstMachineTop"]: problems.append("machines menu is in the header group; stock has two buttons")
# Stock reference positions (run 52708555395): title top 78/454 round, 69/360
# square; first machine row top 257 / 252. Reported, not asserted here.
h = max(n["bounds"][3] for n in a)
stock_title, stock_first = {454: (78, 257), 360: (69, 252)}.get(h, (None, None))
report["stockDelta"] = {"titleTop": title and stock_title is not None and title["bounds"][1] - stock_title,
                        "firstMachineTop": report["firstMachineTop"] and stock_first is not None and report["firstMachineTop"] - stock_first}
print(json.dumps({"stockDelta": report["stockDelta"]}))
# Stock has no filter bar above the list (run 52692017715 showed scope/tag/sort
# controls pushing the rows off screen), and its title sits near the top:
# 17.2 % down on round, 19.2 % on square in the reference.
bar = [n["rid"].rsplit("/", 1)[-1] for n in a if n["rid"].rsplit("/", 1)[-1] in ("scope-all", "scope-pinned", "machine-tag-filter", "machine-sort", "machine-direction")]
if bar: problems.append("filter bar shown on Wear OS: " + ", ".join(bar))
screen_h = max(n["bounds"][3] for n in a)
if title and title["bounds"][1] > 0.35 * screen_h: problems.append(f"heading starts {title['bounds'][1]} px down, below 35% of {screen_h}")
if problems:
    print("WEAR_STOCK_STRUCTURE_FAILURE " + "; ".join(problems), file=sys.stderr); sys.exit(1)
PY
  # List end: scroll as a person would until stock's EdgeButton has risen to
  # the bottom edge, capture it, and require it native, wide, tall and painted.
  ended=0
  for n in $(seq 1 8); do
    adb shell input swipe $((sw / 2)) $((sh * 72 / 100)) $((sw / 2)) $((sh * 32 / 100)) 700
    sleep 2
    observe "$runtime/end.xml" || continue
    adb exec-out screencap -p > "$runtime/end-$suffix.png"
    if python3 "$(dirname "$0")/wear_chrome_check.py" edge "$runtime/end.xml" "$runtime/end-$suffix.png" "$pkg" "$(sed -n 's/.*density: *\([0-9]*\).*/\1/p' "$runtime/wm-density.txt" | tail -1 | awk '{print $1/160}')" > "$runtime/edge-button.json" 2> "$runtime/edge-button.err"; then ended=1; break; fi
  done
  cat "$runtime/edge-button.json" "$runtime/edge-button.err" || true
  test "$ended" -eq 1
  for n in $(seq 1 8); do
    adb shell input swipe $((sw / 2)) $((sh * 32 / 100)) $((sw / 2)) $((sh * 72 / 100)) 700
    sleep 1
  done
  sleep 1
  observe "$runtime/machines.xml"
  machine_target "$runtime/machines.xml" > "$runtime/row-tap.txt"
fi
adb exec-out screencap -p > "$runtime/machines-$suffix.png"
read -r x y < "$runtime/row-tap.txt"
adb shell input tap "$x" "$y"
sleep 2
ready=0
for n in $(seq 1 8); do
  if observe "$runtime/detail.xml" && grep -Fq 'detail-back' "$runtime/detail.xml"; then ready=1; break; fi
  sleep 2
done
test "$ready" -eq 1
adb exec-out screencap -p > "$runtime/detail-$suffix.png"
if grep -Fq 'inspector-start' "$runtime/detail.xml"; then
  echo 'Unexpected visible start action on default-deny wearable' >&2
  exit 1
fi
adb shell input keyevent KEYCODE_BACK
ready=0
for n in $(seq 1 8); do
  if observe "$runtime/return.xml" && machine_target "$runtime/return.xml" >/dev/null; then ready=1; break; fi
  sleep 2
done
test "$ready" -eq 1
adb exec-out screencap -p > "$runtime/return-$suffix.png"
# The machines menu closes the list (stock keeps two header buttons), so scroll
# down to it as a person would; it must appear within six swipes.
found=0
for n in $(seq 0 6); do
  if labeled "$runtime/return.xml" "Machines menu" > "$runtime/options-tap.txt"; then found=1; break; fi
  read -r sw sh < <(sed -n 's/.*\(Override\|Physical\) size: *\([0-9]*\)x\([0-9]*\).*/\2 \3/p' "$runtime/wm-size.txt" | tail -1)
  adb shell input swipe $((sw / 2)) $((sh * 72 / 100)) $((sw / 2)) $((sh * 32 / 100)) 700
  sleep 2
  observe "$runtime/return.xml" || true
done
test "$found" -eq 1
read -r x y < "$runtime/options-tap.txt"
adb shell input tap "$x" "$y"
ready=0
for n in $(seq 1 8); do
  if observe "$runtime/options.xml" && target "$runtime/options.xml" watch-settings-open > "$runtime/settings-tap.txt"; then ready=1; break; fi
  sleep 2
done
test "$ready" -eq 1
adb exec-out screencap -p > "$runtime/options-$suffix.png"
read -r x y < "$runtime/settings-tap.txt"
adb shell input tap "$x" "$y"
ready=0
for n in $(seq 1 8); do
  if observe "$runtime/settings.xml" && grep -Fiq "settings" "$runtime/settings.xml" && grep -Fiq "display" "$runtime/settings.xml"; then ready=1; break; fi
  sleep 2
done
test "$ready" -eq 1
adb exec-out screencap -p > "$runtime/settings-$suffix.png"
if [ "$mode" = stock ] && [ "${WEAR_MEASURE_SCROLL:-0}" = 1 ]; then
  python3 "$(dirname "$0")/wear_chrome_check.py" timetext "$runtime/settings.xml" "$runtime/settings-$suffix.png" "$pkg" | tee "$runtime/settings-timetext.json"
  # Same measurement on the native Settings list, which is long enough to scroll.
  cp "$runtime/settings-$suffix.png" "$runtime/settings-scroll-before-$suffix.png"
  adb shell input swipe $((sw / 2)) $((sh * 72 / 100)) $((sw / 2)) $((sh * 32 / 100)) 700
  sleep 2
  observe "$runtime/settings-scrolled.xml"
  adb exec-out screencap -p > "$runtime/settings-scroll-after-$suffix.png"
  adb logcat -d -s ExactWearStock:I > "$runtime/settings-row-transform.txt"
  python3 "$(dirname "$0")/wear_list_measure.py" --rows=native "$pkg" "$runtime/wm-size.txt" "$runtime/wm-density.txt" \
    "$runtime/settings.xml" "$runtime/settings-scrolled.xml" \
    "$runtime/settings-scroll-before-$suffix.png" "$runtime/settings-scroll-after-$suffix.png" \
    "$runtime/settings-row-transform.txt" > "$runtime/settings-list-measure.json"
  cat "$runtime/settings-list-measure.json"
  # Scroll back to the top before tapping Display. Run 52683956162: on square
  # a swipe starting at 32% (y=115) lay under the two-line Settings header,
  # so the list never moved. Start inside the list at 50% and repeat until
  # Display is back; the top clamps, so an extra swipe does not move it.
  for n in 1 2 3; do
    adb shell input swipe $((sw / 2)) $((sh * 50 / 100)) $((sw / 2)) $((sh * 90 / 100)) 700
    sleep 2
    observe "$runtime/settings.xml"
    if grep -Fiq "display" "$runtime/settings.xml"; then break; fi
  done
  printf '%s\n' "$n" > "$runtime/settings-return-swipes.txt"
  grep -Fiq "display" "$runtime/settings.xml"
fi
if [ "$mode" = stock ]; then
  python3 - "$runtime/settings.xml" "$pkg" <<'PY' > "$runtime/settings-native-tap.txt"
import re,sys,xml.etree.ElementTree as ET
path,pkg=sys.argv[1:]
nodes=[n for n in ET.parse(path).iter("node") if n.get("package")==pkg]
assert not any(n.get("resource-id","").startswith(pkg+":id/settings-section-") for n in nodes), "duplicate Canvas Settings rows"
for n in nodes:
    if n.get("class")!="android.widget.Button" or n.get("clickable")!="true" or n.get("enabled")!="true": continue
    label=n.get("content-desc","") or n.get("text","")
    if "display" not in label.lower(): continue
    b=list(map(int,re.findall(r"-?\d+",n.get("bounds",""))))
    if len(b)==4 and b[2]>b[0] and b[3]>b[1]:
        print((b[0]+b[2])//2,(b[1]+b[3])//2)
        sys.exit(0)
sys.exit(1)
PY
  read -r x y < "$runtime/settings-native-tap.txt"
  adb shell input tap "$x" "$y"
  ready=0
  for n in $(seq 1 8); do
    if observe "$runtime/display.xml" && grep -Fq 'wawona-settings-display' "$runtime/display.xml"; then ready=1; break; fi
    sleep 2
  done
  test "$ready" -eq 1
  adb exec-out screencap -p > "$runtime/display-$suffix.png"
fi
sha256sum "$runtime/"*.png "$runtime/"*.xml > "$runtime/capture-sha256.txt"
if [ "$mode" = stock ]; then
  echo 'Actual canonical Wawona stock M3 machine catalog mounted with native AX button and no duplicate Canvas machine rows; real tap/detail/back/options/settings. Stock paint qualified on the native machine catalog and settings section list; section contents and options may retain Canvas; contour not qualified; backend readiness not asserted.' > "$runtime/status.txt"
else
  echo 'Actual canonical Wawona carrier launched; real AX-derived row and options taps, detail/back/settings verified. Canvas carrier baseline only; stock native M3 row mount not yet run. Backend readiness not asserted.' > "$runtime/status.txt"
fi

if [ -z "$requested_device" ]; then cp "$runtime/status.txt" "$proof/status.txt"; fi
