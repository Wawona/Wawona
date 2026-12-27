# ASTRA-006 Apple verification checkpoint

## Host result, exit 1

Wawona b58bae2d73cfccbaead2ce2419c1321046824bb8, macOS core ABI,
profile-store-safe-remote, Xcode 27.3 (27C47). The same wire client as
XCUITest connects via AF_UNIX. No UI, native gestures or screenshots.
Use staged macosx dependencies, the existing sibling framebuffer-replace
checkout and the XKB directory in a verified simulator bundle.

    (cd Tests/ios-xcuitest && python3 -B -m unittest -v test_handshake)
    WWN_APP="$PWD/.build/receipts/astra005/ios/Wawona.app" scripts/probe-apple-core.sh /tmp/astra006/r6

Use a fresh output path each run. Unit tests exited 0. The single-job
incremental build finished in 5.22 seconds. The sibling checkout was
6643b84073c175f4d3688a3616ae4f5fcd4eb480 with existing local changes.
Its fb-backend-macos/native/fb_metal.m SHA-256 was
65c487de651eabc1148b59136c3815847c3c606acab6dc08ea56f833286e4900.
No clean sibling reproducibility claim. The probe reads raw SHM without
invoking Metal. The dylib digest and exact whole-buffer hashes are in abi.json.

* full.json, exit 0. Eight registry globals. Red, host-injected down,
  motion and up, green, two overlapping contacts with motion and up,
  configure 844 x 390 acknowledged at serial 8, blue. All buffers released.
* restart.json, exit 1. New core, directory, listener and client, purple
  released. Contact 5 received cancel before frame. Contact 6 received
  down and frame, then no cancel by the display sync following injection.
  The client confirms each down before the host cancels. A frame offset
  counts preceding touch events. Both sessions rejected a competing
  owner, disconnected to zero clients and unlinked their socket on stop.

Trace WWNCoreInjectTouchCancel through src/core/state/input.rs to Smithay
0.7.0 src/input/touch/mod.rs. TouchInternal::frame advances current past
pending. TouchInternal::cancel skips that slot when current >= pending.
The core clears local state anyway. Coordinate a shared fix with the core
owner and rerun both orders, including mixed contacts and slot reuse.
Do not synthesize motion or suppress normal frames to pass the test.

## Product handoff

Both preserved ASTRA-005 bundles passed canonical verification and all five
checksums each. Run from Wawona 63d5aa0f5f92fc8b74e88e14bce9c4055d5aea63
with EXACT_ROOT at 3f3541f419f6061d67e5f988291e70215fa776bd and its
apps/wawona linked to that Wawona checkout. The newer test commit is
not the build source. See ../astra-005 for rebuild instructions.

    set -eu
    export EXACT_ROOT="$(cd ../framework006 && pwd)"
    for p in ios ipados; do
        a="$PWD/../apple/.build/receipts/astra005/$p/Wawona.app"
        scripts/exact3-apple.sh verify simulator "$a"
        (cd "$a/.." && shasum -a 256 -c SHA256SUMS)
    done

xcrun simctl list devices available exited 1, CoreSimulatorService connection
invalid, NSPOSIXErrorDomain 61. No running Simulator accessible through
Computer Use. Move to an authorized interactive Mac session with Xcode 27.3,
CoreSimulator access, local socket access and UI automation. Confirm stock
Settings capture, then use the existing UDIDs and configured remote profile.

    export WWN_EXACT_ROOT="$EXACT_ROOT"
    export WWN_PROFILE="${REMOTE_PROFILE:?existing remote machine required}"
    export WWN_OUTPUT_DIR="${EVIDENCE_DIR:?fresh evidence directory required}"
    WWN_APP="$PWD/../apple/.build/receipts/astra005/ios/Wawona.app" scripts/run_ios_xcuitest.sh "$PHONE_UDID" iphone
    WWN_APP="$PWD/../apple/.build/receipts/astra005/ipados/Wawona.app" scripts/run_ios_xcuitest.sh "$PAD_UDID" ipad

Still open: actual product launch, presentation, letterbox, native multitouch
and cancel, UIKit reference comparisons and macOS v54. Device packaging
lacks the pinned iOS Rust target and iphoneos XKB slice. Signing untested.
The simulator minimum remains 17.0. UIEditMenuInteraction and UICalendarView
require an availability path with equivalent behavior for iOS 15.
