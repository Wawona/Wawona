#!/usr/bin/env bash
# Run only against a freshly booted disposable emulator with the verified APK.
set -euo pipefail
serial="$1"; apk="$2"; out="$3"; helper="$4"
pkg=com.aspauldingcode.wawona.exact
component="$pkg/exact.android.ExactActivity"
mkdir -p "$out"
adb() { command adb -s "$serial" "$@"; }
[ "$(adb shell getprop ro.kernel.qemu | tr -d '\r')" = 1 ]
[ "$(adb shell getprop ro.product.cpu.abi | tr -d '\r')" = x86_64 ]
[ "$(adb shell getprop sys.boot_completed | tr -d '\r')" = 1 ]
adb shell getprop ro.build.fingerprint > "$out/fingerprint.txt"
adb shell wm size > "$out/size.txt"
adb shell wm density > "$out/density.txt"
adb shell am get-config > "$out/config.txt"
adb shell settings get system font_scale > "$out/font-scale.txt"
sha256sum "$apk" > "$out/apk-sha256.txt"
adb install -r "$apk" | tee "$out/install.txt"
grep -Fx Success "$out/install.txt"
adb shell am force-stop "$pkg"
adb shell am start -W -n "$component" | tee "$out/launch.txt"
grep -F 'Status: ok' "$out/launch.txt"
adb shell dumpsys activity activities > "$out/activities.txt"
grep -E '(ResumedActivity|topResumedActivity).*com.aspauldingcode.wawona.exact' "$out/activities.txt"

dump() {
    local tmp="$1.tmp"
    rm -f "$tmp"
    adb shell rm -f /data/local/tmp/wwn-ui.xml || return 1
    adb shell uiautomator dump /data/local/tmp/wwn-ui.xml >/dev/null || return 1
    if ! adb exec-out cat /data/local/tmp/wwn-ui.xml > "$tmp" || ! grep -q '^<?xml' "$tmp"; then
        rm -f "$tmp"
        return 1
    fi
    adb shell rm -f /data/local/tmp/wwn-ui.xml || return 1
    mv "$tmp" "$1"
}
has() { java "$helper" has "$1" "$pkg" "${@:2}"; }
system_waits=0
wait_for_system_ui() {
    local xml="$1" center x y
    [ "$system_waits" -lt 2 ] || return 1
    center=$(java "$helper" system-wait "$xml" android "System UI isn't responding") || return 1
    read -r x y <<< "$center"
    local dims w h
    dims=$(sed -n 's/^Physical size: //p' "$out/size.txt" | tr -d '\r')
    IFS=x read -r w h <<< "$dims"
    [[ "$x" =~ ^[0-9]+$ && "$y" =~ ^[0-9]+$ && "$w" =~ ^[0-9]+$ && "$h" =~ ^[0-9]+$ ]] || return 1
    [ "$x" -lt "$w" ] && [ "$y" -lt "$h" ] || return 1
    system_waits=$((system_waits+1))
    cp "$xml" "$out/system-ui-anr-$system_waits.xml" || return 1
    adb exec-out screencap -p > "$out/system-ui-anr-$system_waits.png" || return 1
    sha256sum "$out/system-ui-anr-$system_waits.png" "$out/system-ui-anr-$system_waits.xml" >> "$out/system-ui-recovery-hashes.txt" || return 1
    printf 'system-ui-anr-wait\t%s\t%s\n' "$x" "$y" >> "$out/system-ui-recovery.tsv"
    adb shell input tap "$x" "$y" || return 1
    sleep 15
}
capture() {
    local stage="$1"; shift
    for _ in $(seq 1 30); do
        if ! dump "$out/$stage.xml"; then
            sleep 3
            continue
        fi
        if wait_for_system_ui "$out/$stage.xml"; then
            continue
        fi
        if has "$out/$stage.xml" "$@"; then
            adb exec-out screencap -p > "$out/$stage.png"
            test "$(od -An -tx1 -N8 "$out/$stage.png" | tr -d ' \n')" = 89504e470d0a1a0a
            if dump "$out/$stage-after.xml" && has "$out/$stage-after.xml" "$@"; then
                sha256sum "$out/$stage.png" "$out/$stage.xml" "$out/$stage-after.xml" >> "$out/capture-hashes.txt"
                printf '%s\tverified\n' "$stage" >> "$out/stages.tsv"
                return 0
            fi
            mv "$out/$stage.png" "$out/$stage-blocked.png"
        fi
        sleep 3
    done
    printf '%s\tblocked\n' "$stage" >> "$out/stages.tsv"
    return 1
}
tap() {
    local label="$1"; shift
    local target x y
    local ready=0
    for _ in $(seq 1 6); do
        if dump "$out/current.xml" && target=$(java "$helper" tap "$out/current.xml" "$pkg" "$label" "$@"); then
            ready=1
            break
        fi
        sleep 2
    done
    [ "$ready" = 1 ] || return 1
    read -r x y <<< "$target"
    local dims w h
    dims=$(sed -n 's/^Physical size: //p' "$out/size.txt" | tr -d '\r')
    IFS=x read -r w h <<< "$dims"
    [[ "$x" =~ ^[0-9]+$ && "$y" =~ ^[0-9]+$ && "$w" =~ ^[0-9]+$ && "$h" =~ ^[0-9]+$ ]]
    [ "$x" -lt "$w" ] && [ "$y" -lt "$h" ]
    printf '%s\t%s\t%s\n' "$label" "$x" "$y" >> "$out/input.tsv"
    adb shell input tap "$x" "$y"
}

# Use only the built-in public sample catalog in fresh disposable app data.
# This native candidate only mounts the idle JNI probe surface, does not
# connect a remote host or emit client frame events.
capture machines Machines '^Apple Container'
if [ "${WWN_ANDROID_SEMANTIC_REPLAY:-0}" = 1 ]; then
    adb shell dumpsys window windows > "$out/cold-window-flags.txt"
    adb shell dumpsys window displays > "$out/cold-display-flags.txt"
    adb shell input keyevent KEYCODE_HOME
    adb shell am start -W -n "$component" > "$out/resume-launch.txt"
    grep -F 'Status: ok' "$out/resume-launch.txt"
    adb shell dumpsys activity activities > "$out/resume-activities.txt"
    grep -E '(ResumedActivity|topResumedActivity).*com.aspauldingcode.wawona.exact' "$out/resume-activities.txt"
    capture machines-resume Machines '^Apple Container'
    adb shell dumpsys window windows > "$out/resume-window-flags.txt"
    adb shell dumpsys window displays > "$out/resume-display-flags.txt"
fi
tap Settings
capture settings Settings Display
tap Display
capture display Display 'Color Operations / HDR'
if [ "${WWN_ANDROID_SEMANTIC_REPLAY:-0}" = 1 ]; then
    java "$helper" absent "$out/display.xml" "$pkg" "Force Server-Side Decorations"
fi
# Wide Settings keeps a visible Done action even on a detail. From
# compact detail, use its actual Back to Settings control first.
# Never send a speculative OS Back: on wide layout that exits the app.
if ! tap Done 'Close Settings'; then
    tap 'Back to Settings'
    tap Done 'Close Settings'
fi
capture machines-return Machines '^Apple Container'
tap '^Apple Container'
capture machine '^Apple Container' '^Start'
if [ "${WWN_ANDROID_SEMANTIC_REPLAY:-0}" = 1 ]; then
    java "$helper" absent "$out/machine.xml" "$pkg" "Guest must connect to this Mac" "Local container" "^Default · New Window" "^Default · Client"
fi
tap 'Start Bridge' Start
if [ "${WWN_ANDROID_SHM_REPLAY:-0}" = 1 ]; then
    color_helper="$(dirname "$helper")/AndroidShmColorEvidence.java"
    capture shm-first 'Local Wayland SHM: first client frame posted and released'
    java "$color_helper" yellow "$out/shm-first.png" | tee "$out/shm-first-color.txt"
    capture shm-second 'Local Wayland SHM: two client frames posted and released'
    java "$color_helper" quadrants "$out/shm-second.png" | tee "$out/shm-second-color.txt"
    if [ "${WWN_ANDROID_SHM_INPUT_REPLAY:-0}" = 1 ]; then
        dump "$out/pre-touch.xml"
        has "$out/pre-touch.xml" 'Local Wayland SHM: two client frames posted and released'
        coords=$(java "$helper" surface-swipe "$out/pre-touch.xml" "$pkg" android.view.SurfaceView)
        read -r x1 y1 x2 y2 <<< "$coords"
        dims=$(sed -n 's/^Physical size: //p' "$out/size.txt" | tr -d '\r')
        IFS=x read -r w h <<< "$dims"
        [[ "$x1" =~ ^[0-9]+$ && "$y1" =~ ^[0-9]+$ && "$x2" =~ ^[0-9]+$ && "$y2" =~ ^[0-9]+$ ]]
        [ "$x1" -lt "$x2" ] && [ "$y1" -lt "$y2" ] && [ "$x2" -lt "$w" ] && [ "$y2" -lt "$h" ]
        printf 'native-touch-swipe\t%s\t%s\t%s\t%s\n' "$x1" "$y1" "$x2" "$y2" >> "$out/input.tsv"
        adb shell input touchscreen swipe "$x1" "$y1" "$x2" "$y2" 500
        capture shm-touch-causal 'Local Wayland SHM: native touch produced third client frame'
        java "$color_helper" magenta "$out/shm-touch-causal.png" | tee "$out/shm-touch-color.txt"
    fi
    tap 'Close session'
    capture machines-after-close Machines '^Apple Container'
    adb logcat -d -s WawonaPresent > "$out/native-jni.log"
    grep -F 'Idle native core JNI probe result=1' "$out/native-jni.log"
    grep -F 'Native XKB rules installed entries=294 payload_sha256=df7397ad3636b7a6c59d9efbc2ba7c3a95714fc27444691cfe98703178cb5f38; private runtime selected' "$out/native-jni.log"
    grep -F 'Native core startup/teardown probe result=1' "$out/native-jni.log"
    grep -F 'Local SHM proof native_posted=1 client_protocol_progress=3; no scanout claim' "$out/native-jni.log"
    grep -F 'Local SHM proof native_posted=2 client_protocol_progress=15; no scanout claim' "$out/native-jni.log"
    grep -F 'Local SHM proof worker stopped and native socket removed' "$out/native-jni.log"
    if [ "${WWN_ANDROID_SHM_INPUT_REPLAY:-0}" = 1 ]; then
        grep -F 'Local SHM proof native_posted=3 client_protocol_progress=127; no scanout claim' "$out/native-jni.log"
        echo 'actual-package-launch=verified; native-core=verified; local-Wayland-client-SHM=verified; native-touch-down-motion-up-frame=verified; causal-third-client-release=verified; visible-client-pixels=verified; teardown=verified; touch-cancel=not-run; multitouch=not-run; remote-transport=not-run; GPU-import=not-run; physical-device=not-run' > "$out/status.txt"
    else
        echo 'actual-package-launch=verified; native-core=verified; local-Wayland-client-SHM=verified; native-window-post=verified; visible-client-pixels=verified; teardown=verified; remote-transport=not-run; Wayland-input=not-run; GPU-import=not-run; physical-device=not-run' > "$out/status.txt"
    fi
    exit 0
elif [ "${WWN_ANDROID_STARTUP_REPLAY:-0}" = 1 ]; then
    capture core-probe 'Native Wayland core started and stopped; no Wayland client attached'
else
    capture core-probe 'Native core JNI probe passed; no Wayland client attached'
fi
adb logcat -d -s WawonaPresent > "$out/native-jni.log"
grep -F 'Idle native core JNI probe result=1' "$out/native-jni.log"
if [ "${WWN_ANDROID_STARTUP_REPLAY:-0}" = 1 ]; then
    grep -F 'Native XKB rules installed entries=294 payload_sha256=df7397ad3636b7a6c59d9efbc2ba7c3a95714fc27444691cfe98703178cb5f38; private runtime selected' "$out/native-jni.log"
    grep -F 'Native core startup/teardown probe result=1' "$out/native-jni.log"
    echo 'actual-package-launch=verified; UI-navigation=verified; native-idle-core-JNI=verified; native-core-start-bind-stop-remove=verified; XKB-runtime-resource=verified; Wayland-client-frame=not-run; Wayland-input=not-run; physical-device=not-run' > "$out/status.txt"
else
    echo 'actual-package-launch=verified; UI-navigation=verified; native-idle-core-JNI=verified; Wayland-client-frame=not-run; Wayland-input=not-run; physical-device=not-run' > "$out/status.txt"
fi
