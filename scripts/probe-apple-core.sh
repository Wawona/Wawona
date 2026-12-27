#!/bin/bash
# Exercise the mobile protocol profile on macOS without a simulator.
set -euo pipefail
cd "$(dirname "$0")/.."
out=${1:?supply a new output directory}
if [[ -z ${WAWONA_XKB_DATAROOT:-} ]]; then
    export WAWONA_XKB_DATAROOT="${WWN_APP:?set WWN_APP to the verified simulator bundle}/xkb"
fi
test -f "$WAWONA_XKB_DATAROOT/rules/evdev"
export XKB_CONFIG_ROOT="$WAWONA_XKB_DATAROOT"
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_BUILD_JOBS=1
PKG_CONFIG_PATH=$(python3 -c 'import json; print(":".join(json.load(open(".deps/macosx/slice.json"))["pkgconfig_dirs"]))')
export PKG_CONFIG_PATH
lib=("$PWD"/.deps/macosx/store/*libxkbcommon-*/lib/libxkbcommon.dylib)
[[ ${#lib[@]} == 1 && -f "${lib[0]}" ]] || { echo "Expected one staged macOS libxkbcommon" >&2; exit 1; }
cargo rustc --offline --locked -j 1 --lib --crate-type cdylib --no-default-features \
    --features profile-store-safe-remote -- -L "native=${lib[0]%/*}"
DYLD_LIBRARY_PATH=$(cat .deps/macosx/dyld_library_path)
export DYLD_LIBRARY_PATH
unset XDG_RUNTIME_DIR
exec python3 -B Tests/ios-xcuitest/core_probe.py "${CARGO_TARGET_DIR:-target}/debug/libwawona.dylib" "$out"
