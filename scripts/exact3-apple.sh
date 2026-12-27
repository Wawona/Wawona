#!/usr/bin/env bash
# Exact 3 product build and receipt boundary. Run from xtask or the simulator lane.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
exact=${EXACT_ROOT:-"$root/../exact"}
action=${1:?build, verify or preflight}
kind=${2:?simulator or device}
case "$kind" in
  simulator) sdk=iphonesimulator; platform=IOSSIMULATOR ;;
  device) sdk=iphoneos; platform=IOS ;;
  *) exit 64 ;;
esac
fail() { echo "Exact 3: $*" >&2; exit 1; }
pin=$(sed -n 's/^pinned_commit = "\([0-9a-f]*\)"$/\1/p' "$root/exact3-integration.toml")
[[ "$pin" =~ ^[0-9a-f]{40}$ ]] || fail "missing or ambiguous framework pin"
source_head=$(git -C "$root" rev-parse HEAD)
check_sources() {
    [[ $(git -C "$exact" rev-parse HEAD) == "$pin" ]] || fail "framework HEAD differs from $pin"
    git -C "$exact" diff --quiet HEAD -- || fail "tracked framework sources changed"
    [[ $(git -C "$root" rev-parse HEAD) == "$source_head" ]] || fail "product HEAD changed"
    git -C "$root" diff --quiet HEAD -- || fail "tracked product sources changed"
    [[ "$exact/apps/wawona" -ef "$root/apps/wawona-exact3" ]] || fail "wrong staged product"
}
check_sources
backend="$root/.build/backend/$sdk"
case "${WWN_APPLE_SMITHAY-}" in
  "") [[ -z ${WWN_APPLE_SMITHAY+x} ]] || fail "empty Apple Smithay profile" ;;
  common-cancel)
    [[ "$kind" == simulator ]] || fail "common-cancel is simulator only"
    backend="$backend-common-cancel"
    ;;
  *) fail "unsupported Apple Smithay profile" ;;
esac
[[ "$action" != preflight ]] || exit 0
app=${3:-"$exact/target/skelios/$kind-wawona-core-release/Wawona.app"}
[[ "$app" == /* ]] || app="$PWD/$app"
receipt="$app.astra-receipt"
exe="$app/Wawona"
digest() { shasum -a 256 "$1" | awk '{print $1}'; }
verify_link() {
    [[ -f "$exe" ]] || fail "missing linked executable"
    local records
    [[ $(xcrun vtool -show-build "$exe" | awk '$1 == "platform" {print $2}') == "$platform" ]] || fail "wrong Mach-O platform"
    records=$(LC_ALL=C grep -aoE 'WWN_EXACT=[0-9a-f]{40}' "$exe" || :)
    [[ "$records" == "WWN_EXACT=$pin" ]] || fail "missing, stale or ambiguous linked pin"
    for part in rules/evdev keycodes/evdev types/complete compat/complete symbols/us; do
        [[ -s "$app/xkb/$part" ]] || fail "missing xkb/$part"
    done
}
identity() {
    local hash
    hash=$(digest "$exe")
    [[ "$hash" =~ ^[0-9a-f]{64}$ ]] || fail "executable hash unavailable"
    printf 'framework=%s\nproduct=%s\nsdk=%s\nexecutable_sha256=%s\n' "$pin" "$source_head" "$sdk" "$hash"
    if [[ -n ${WWN_APPLE_SMITHAY:-} ]]; then
        local evidence=("$backend" "$exe")
        if [[ "$action" == verify && ( -e "${app%/*}/common.json" || -e "${app%/*}/libwawona.a" ) ]]; then
            evidence+=("${app%/*}")
        fi
        (cd "$root" && python3 -B scripts/apple_smithay.py identity "${evidence[@]}") || fail "common source evidence failed"
    elif LC_ALL=C grep -aq 'WWN_SMITHAY=' "$exe"; then
        fail "common profile requires explicit opt-in"
    fi
    (cd "$app" && find xkb -type f -print | LC_ALL=C sort | while IFS= read -r file; do shasum -a 256 "$file"; done)
}
case "$action" in
  build)
    [[ $# == 2 ]] || fail "build output is canonical"
    lib="$backend/lib"
    [[ -f "$lib/libwawona.a" ]] || fail "missing $sdk backend"
    xkb=${EXACT_IOS_XKB_DIR:-"$root/.deps/$sdk/bundle/share/X11/xkb"}
    [[ -s "$xkb/rules/evdev" ]] || fail "missing XKB database"
    xkb_lib=("$root/.deps/$sdk/store/"*xkbcommon*/lib/libxkbcommon.a)
    [[ ${#xkb_lib[@]} == 1 && -f ${xkb_lib[0]} ]] || fail "expected one xkbcommon archive"
    export EXACT_IOS_XKB_DIR="$xkb" EXACT_IOS_LIB_DIRS="$lib:$(dirname "${xkb_lib[0]}")"
    cd "$exact"
    # cargo xtask exports the product nightly. Exact owns a different pinned
    # compiler and its build-time targets. Bind source discovery to this checkout.
    export EXACT_TOOLCHAIN_ROOT="$(pwd -P)"
    channel=$(sed -n 's/^channel = "\([^"]*\)"$/\1/p' rust-toolchain.toml)
    [[ -n "$channel" && "$channel" != *$'\n'* ]] || fail "missing or ambiguous Exact Rust channel"
    rustup run "$channel" cargo run --locked -j 1 -p exact-apple-tool -- build "$kind" --app apps/wawona/app.contract core
    check_sources
    verify_link
    tmp=$(mktemp "$app.receipt.XXXXXXXX")
    identity > "$tmp"
    mv "$tmp" "$receipt"
    ;;
  verify) ;;
  *) exit 64 ;;
esac
verify_link
[[ -s "$receipt" ]] || fail "missing build receipt"
identity | cmp - "$receipt" || fail "receipt differs from linked product"
