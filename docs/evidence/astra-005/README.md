# ASTRA-005 Apple product builds

Recorded Wawona 63d5aa0f5f92fc8b74e88e14bce9c4055d5aea63 against Exact
3f3541f419f6061d67e5f988291e70215fa776bd. The later Exact test-only
93020e56fa92c815e833042b2a0d936bb9ef7b74 is outside this build.
Xcode 27.3 (27C47), arm64 simulator SDK 27.3, minimum 17.0.
Both commands select the universal app. The iPad command reused unchanged
objects. Both produced the same executable and byte-identical receipt.
The JSON files retain original tool artifact records and selected checks.
The receipt binds the source commit, so verify a rebuild with its own receipt.

## Reproduce

Use clean sibling worktrees with the Wawona source and the pinned Exact
source above. From Wawona, with the staged dependency slices available,
use an empty apps/wawona slot. Leave any existing product symlink intact.

    export EXACT_ROOT="$(cd ../exact && pwd -P)"
    export DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer
    export CARGO_BUILD_JOBS=1
    export CARGO_NET_OFFLINE=true
    test -e "$EXACT_ROOT/apps/wawona" || ln -s "$PWD/apps/wawona-exact3" "$EXACT_ROOT/apps/wawona"
    cargo xtask build ios
    scripts/exact3-apple.sh verify simulator
    cargo xtask build ipados
    scripts/exact3-apple.sh verify simulator
    python3 docs/evidence/astra-005/check-xkb.py "$EXACT_ROOT/target/skelios/simulator-wawona-core-release/Wawona.app/xkb"
    (cd Tests/ios-xcuitest && python3 -B -m unittest -v test_handshake)

The first build at e18c506f exited 1. Wawona's nightly reached Exact's web
build dependency without wasm32-unknown-unknown. The builder now selects
Exact's own channel. Both linked binaries and Rust archives contained
one full pin marker. Five separate controls per build exited 1 as expected.
They used the 26bc873f checkout, the d1d2ed68 executable, device verification
on the simulator binary, a missing receipt and the d1d2ed68 receipt.
The macOS libxkbcommon probe compiled the bundled evdev US map with default
include paths disabled. No iOS keyboard interaction is implied.

## Execution boundary

Shell simctl list devices available exited 1 with CoreSimulator error 61.
An isolated AF_UNIX bind succeeded. Computer Use found no running Simulator.
No further interactive Xcode approvals were requested. No new product PNGs,
client logs or device launches. The 28 selected cached macOS core tests
and five Python predicate tests passed. The latter include rejection of
out-of-order touches, sequential contacts and missing or duplicate releases.

Use a signed-in Mac session with working simctl, a configured remote profile
and a dedicated simulator for each form factor. Set WWN_PROFILE and run
scripts/run_ios_xcuitest.sh with the booted UDID and iphone or ipad.
Keep each output directory. Inspect live frames and client events, cancel,
background cleanup, controls, larger text and matched native visual states
before changing the Contract workaround. The focused cases are documented
in Exact apple/tool/tests/navigation/hidden-tabs.

Both SDKs rejected UIEditMenuInteraction and UICalendarView at 15.0 and
accepted them at 16.0. Legacy menu and inline date picker probes typechecked
at 15.0. Selection, dismissal, excluded dates and calendar semantics need
behavioral coverage. No minimum changed. Physical packaging still needs
aarch64-apple-ios for Exact 1.100.1 (E0463, rustup component installation
rolled back with os error 2), a staged device XKB data tree and an authorized
signing profile. The device slice had libxkbcommon but no bundled XKB tree.
