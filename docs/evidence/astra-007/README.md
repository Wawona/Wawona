# ASTRA-007. Common Smithay cancellation on the Apple host ABI

The paired run at Wawona b95594c89354384fa24c0a8af9169c4c537f64d6 changes
only the Smithay source selection between builds. Stock exited 1. Common
exited 0. Both used the macOS C ABI with profile-store-safe-remote, raw SHM
and host-injected input. This is an opt-in test profile. It does not change
the default Cargo resolution, the pinned Exact product or any other host.

## Reproduce the paired run

Start at that Wawona commit with the existing macosx dependency slice,
sibling framebuffer-replace, local Cargo archive and verified ASTRA-005
XKB bundle. Fetch #277 if its object is missing. Choose a fresh sibling
directory for the detached checkout. Never overlay a working tree.

    set -eu
    pin=7b2667fda6fcd6c04c43add94ea7d4aefe922c4a
    git cat-file -e "$pin" || git fetch --no-tags origin refs/pull/277/head
    git worktree add --detach ../bootstrap007 "$pin"
    export DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer
    export WWN_APP="$PWD/.build/receipts/astra005/ios/Wawona.app"
    out=$(mktemp -d)
    (cd Tests/ios-xcuitest && python3 -B -m unittest -v test_handshake)
    unset WWN_SMITHAY_BOOTSTRAP
    rc=0
    scripts/probe-apple-core.sh "$out/stock" || rc=$?
    test "$rc" = 1
    grep -F 'framed expected exactly one cancel' "$out/stock/restart.json"
    cp target/debug/libwawona.dylib "$out/old.dylib"
    export WWN_SMITHAY_BOOTSTRAP="$(cd ../bootstrap007 && pwd -P)"
    export WWN_SMITHAY_ARCHIVE="$(echo "$HOME"/.cargo/registry/cache/*/smithay-0.7.0.crate)"
    scripts/probe-apple-core.sh "$out/common"
    git diff --exit-code -- Cargo.toml Cargo.lock exact3-integration.toml

The archive glob assumes one registry cache. Set the variable explicitly
if more than one matches. Both root locks had SHA-256
135177ff2d8e1edc4bd0f3ac8246fc186f4500e75d4a980bc9b5a79a678ffe00.
The #277 patch blob is 5bee5b25c378d6a0bdda3954bae5fc1c965ce895.
The standalone bootstrap generated 270 files and matched #277's macOS
source key and tree digest. The paired run reused that verified tree.
The runner uses the bootstrap's own archive and tree checks, a single
Cargo paths override scoped to cargo rustc, --locked and --offline.
It checks Cargo's artifact messages, the linked dependency file, the
bootstrap again with --check and the dylib bytes before loading.
No Windows profile or local copy of the patch. Each build.json contains
the actual toolchain, features, input and artifact hashes. Both used macOS
27.2.1 (26B131), SDK 27.3, Python 3.14.10, one build job and the same
pre-existing modified sibling as ASTRA-006 (fb_metal.m SHA-256
65c487de651eabc1148b59136c3815847c3c606acab6dc08ea56f833286e4900).
No clean sibling or Metal execution claim.

## Wire evidence

* In full.json each client saw eight allowed globals, submitted red,
  received down, motion and up, then submitted green. Two overlapping
  contacts moved and ended. The client acknowledged the 844 x 390
  configure, supplied blue and received all three buffer releases.
* Each restart.json covers a new core, owned directory, socket, client
  and purple buffer. The host flushed each phase. The client synchronized
  with wl_display.sync before authorizing cancel and again before late
  events. Frame offsets count preceding non-frame touch events.
* For pending slot 5 both profiles emitted one cancel. For framed slot 5
  only common emitted cancel. For framed 5 plus pending 6 both profiles
  emitted one cancel to the shared target. The mixed case alone would
  miss the stock defect. No duplicate cancel, late up or stale frame was
  received after the second cancel and late ups. Reusing slots 5 and 6
  yielded down/down, motion/motion and up/up with one frame per pair.
* Each abi.json records exact whole-buffer hashes, competing owner
  rejection, client exits, disconnect to zero and listener unlink at Stop.
  Both runs completed teardown, including the failed control.

Additional refusals each exited 1 before a session. See refusals.txt.

    WWN_SMITHAY_BOOTSTRAP="$PWD" scripts/probe-apple-core.sh "$out/wrong-source"
    printf bad > "$out/invalid.crate"
    WWN_SMITHAY_ARCHIVE="$out/invalid.crate" scripts/probe-apple-core.sh "$out/bad-archive"
    mkdir "$out/mismatch"
    cp "$out/common/build.json" "$out/mismatch/"
    python3 -B Tests/ios-xcuitest/core_probe.py "$out/old.dylib" "$out/mismatch"

## Apple availability and behavior

Run the following from the Wawona root using the #9 test checkout at
93020e56fa92c815e833042b2a0d936bb9ef7b74. No product floor changed.

    evidence="$PWD/docs/evidence/astra-007"
    work=$(mktemp -d)
    (cd ../exact005-tests && bash "$evidence/availability.sh" "$work/15" 15.0)
    (cd ../exact005-tests && bash "$evidence/availability.sh" "$work/16" 16.0)
    (cd ../exact005-tests && bash "$evidence/behavior.sh" "$work/behavior")
    bash "$evidence/menu.sh" ../exact004/target/skelios/simulator-wawona-core-release "$work/menu"

The 15.0 command exits 1. Chrome.swift uses UINavigationItem.backAction
at 112, 117, 127 and 131, and UIAction.performWithSender at 629.
All three navigation/accessibility variants failed for both SDKs. The
16.0 command exits 0 for all six builds. These are linked arm64 fixtures,
not launches or signed physical-device results.

The menu command checks the preserved executable digest and prints the
generated Links.swift and extracted hook hashes. Its isolated generated
hasMenuInteraction hook from swift_hooks.rs:866 fails at 15 and typechecks
at 16. The binary imports UIEditMenuInteraction and contains the back
selectors. No UICalendarView import was observed in that binary. Calendar
availability in other Exact configurations remains a separate question.

An availability guard that drops the action loses the navigation veto.
Navigation.swift installs guarded actions only for eligible routes and checks the top route at invocation.
ModalPresent.swift uses routeBackAction to gate pop gestures. An older
path would need to preserve that guard across the system button, bound
item, interactive edge gesture, modal and inspector transitions, and
restore unguarded Back. A direct callback can avoid performWithSender
but does not intercept the native Back button. Menu detection also
needs the older responder and dismissal path. No fallback parity claim.

behavior.sh exited 0 with the existing CALayer visibility fixture and
Exact's Foundation picker harness in seven time zones. The harness uses
a test control. It cannot establish native UIKit behavior.

## Open gates

ASTRA-005 remains Wawona 63d5aa0f5f92fc8b74e88e14bce9c4055d5aea63
with Exact 3f3541f419f6061d67e5f988291e70215fa776bd, minimum 17.0.
Neither preserved app includes this test override. Product adoption
requires a separate resolver decision and a canonical rebuild with new
link and source receipts. Computer Use found no running Simulator.
The prior CoreSimulatorService error 61 remains unresolved. No repeated
simctl or approval requests. Use the authorized Mac handoff in ASTRA-006
for stock Settings and real product XCUITest. No new screenshots, physical
touch, letterbox, signing, native UI comparison or macOS v54 acceptance.
