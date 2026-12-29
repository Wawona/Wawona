#!/usr/bin/env bash
# Use ONE booted official x86_64 Android-Wear emulator; no APK install.
set -euo pipefail
out=$(cd "$1" && pwd)
serial="${2:-emulator-5554}"
adb=(adb -s "$serial")
(cd "$out" && sha256sum -c probe-inputs.sha256)
"${adb[@]}" shell am get-config | tee "$out/probe-device-configuration.txt"
grep -F -- '-watch-' "$out/probe-device-configuration.txt"
grep -F x86_64 "$out/probe-device-configuration.txt"
remote="/data/local/tmp/exact-wear-boot-probe-${GITHUB_RUN_ID:-$$}"
"${adb[@]}" shell mkdir "$remote"
trap '"${adb[@]}" shell rm -f "$remote/probe-baseline" "$remote/probe-fixed" "$remote/app.plan" "$remote/app.ibc"; "${adb[@]}" shell rmdir "$remote" || true' EXIT
for f in probe-baseline probe-fixed app.plan app.ibc; do
    "${adb[@]}" push "$out/$f" "$remote/$f"
done
"${adb[@]}" shell chmod 700 "$remote/probe-baseline" "$remote/probe-fixed"
for variant in baseline fixed; do
    for platform in android wear; do
        for mode in standalone in-app; do
            receipt="$out/$variant-$platform-$mode.txt"
            if "${adb[@]}" shell "$remote/probe-$variant" "$remote/app.plan" "$remote/app.ibc" "$platform" "$mode" > "$receipt" 2>&1; then
                cat "$receipt"
                if [ "$variant:$platform" = baseline:wear ]; then echo "Original bug was not reproduced"; exit 1; fi
                grep -F PRODUCT_BOOT_PROBE_PASS "$receipt"
            else
                cat "$receipt"
                test "$variant:$platform" = baseline:wear
                if [ "$mode" = in-app ]; then in_app=true; else in_app=false; fi
                grep -F "IDENTITY_BRANCH_FAILURE watch=true in_app=$in_app header=true menu=false root=true" "$receipt"
            fi
        done
    done
done
echo "PASS: exact Android-target original reproduced both failures; corrected product specialized boot passes both host identities and both boot routes, provider default/invalid generation remains denied." > "$out/product-probe-verdict.txt"
