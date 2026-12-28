#!/usr/bin/env bash
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
runner="$root/Tests/ios-xcuitest"
udid=${1:?simulator UDID required}
prefix=${2:?iphone or ipad required}
case "$prefix" in iphone|ipad) ;; *) exit 64 ;; esac
profile=${WWN_PROFILE:?set to the unique name of a configured remote profile}
[[ "$profile" != 'Apple Container' ]] || exit 64
export EXACT_ROOT="${WWN_EXACT_ROOT:-${EXACT_ROOT:-$root/../exact}}"
app=${WWN_APP:-"$EXACT_ROOT/target/skelios/simulator-wawona-core-release/Wawona.app"}
parent=${WWN_OUTPUT_DIR:-/tmp}
mkdir -p "$parent"
out=$(mktemp -d "$(cd "$parent" && pwd)/wwn-$prefix.XXXXXXXX")
echo "$out"
sync="$out/sync"
mkdir "$sync"
watcher=''
finish() {
    rc=$?
    trap - EXIT
    if [[ -n "$watcher" ]]; then kill "$watcher" 2>/dev/null || :; wait "$watcher" || :; fi
    echo "$rc" > "$out/exit"
    cd "$out"
    find . -type f ! -name SHA256SUMS -print0 | xargs -0 shasum -a 256 > SHA256SUMS
    exit "$rc"
}
trap finish EXIT
"$root/scripts/exact3-apple.sh" verify simulator "$app"
cp "$app.astra-receipt" "$out/build.receipt"
bundle=com.aspauldingcode.wawona.exact
{
    echo "$udid $prefix"
    git -C "$root" rev-parse HEAD
    git -C "$EXACT_ROOT" rev-parse HEAD
    xcodebuild -version
    xcrun --sdk iphonesimulator --show-sdk-version
    shasum -a 256 "$app/$(plutil -extract CFBundleExecutable raw "$app/Info.plist")"
} > "$out/source.txt"
xcrun simctl list devices booted -j > "$out/devices.json"
if [[ ${WWN_INSTALLED:-0} == 1 ]]; then
    installed=$(xcrun simctl get_app_container "$udid" "$bundle" app)
    xcrun codesign --verify --strict "$installed"
    for name in Wawona Info.plist app.ibc hello.plan; do
        cmp "$app/$name" "$installed/$name"
    done
else
    xcrun simctl install "$udid" "$app"
fi
data=$(xcrun simctl get_app_container "$udid" "$bundle" data)
hint="$data/tmp/wawona-active-socket.txt"
if [[ -s "$hint" && -S "$(cat "$hint")" ]]; then echo "Active session on simulator" >&2; exit 1; fi
rm -f "$hint"
await_condition() {
    local deadline=$((SECONDS+240))
    until "$@"; do
        if (( SECONDS >= deadline )); then echo "Timeout: $*" >&2; return 1; fi
        sleep 0.1
    done
}
live() { [[ -s "$hint" && -S "$(cat "$hint")" ]]; }
(
    previous=''
    for cycle in 1 2; do
        mode=full
        if [[ $cycle == 2 ]]; then
            mode=restart
            await_condition test -f "$sync/restarted"
        fi
        await_condition live
        socket=$(cat "$hint")
        echo "$mode connected path=$socket"
        [[ -S "$socket" && "$socket" != "$previous" ]] || exit 1
        python3 "$runner/wl_shm_handshake_client.py" --socket "$socket" --sync-dir "$sync" \
            --mode "$mode" --out "$out/${prefix}_wl_$mode.json"
        [[ -S "$socket" ]] || exit 1
        touch "$sync/${mode}_done"
        await_condition test -f "$sync/stopped_$cycle"
        await_condition test ! -e "$socket"
        echo "$mode unlinked path=$socket"
        previous=$socket
        touch "$sync/unlinked_$cycle"
    done
) > "$out/client.log" 2>&1 &
watcher=$!
TEST_RUNNER_WWN_SHOT_PREFIX="$prefix" TEST_RUNNER_WWN_RUN_DIR="$out" TEST_RUNNER_WWN_PROFILE="$profile" \
    xcodebuild test -jobs 1 -derivedDataPath "${WWN_DERIVED:-$parent/WWNDerivedData-$udid}" -project "$runner/WawonaXCUITest.xcodeproj" -scheme WawonaProductUITests \
    -destination "id=$udid" -only-testing:WawonaProductUITests/WawonaProductUITests -parallel-testing-enabled NO CODE_SIGNING_ALLOWED=YES CODE_SIGN_IDENTITY="-" \
    -resultBundlePath "$out/$prefix.xcresult" > "$out/test.log" 2>&1
wait "$watcher"
watcher=''
