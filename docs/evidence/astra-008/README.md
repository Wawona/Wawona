# ASTRA-008. Opt-in Apple simulator product

Wawona 3f0e1163a5cadd349b67e75a9434102463c392d5, Exact
3f3541f419f6061d67e5f988291e70215fa776bd, common Smithay bootstrap
7b2667fda6fcd6c04c43add94ea7d4aefe922c4a from draft #277.
The archived ASTRA-005 binaries remain stock. No Windows patch profile,
default dependency change, framework change or deployment floor change.

## Reproduce

Run from the recorded Wawona build commit, before the evidence commit.
Use clean sibling Exact and bootstrap checkouts, the staged Apple and macOS
slices, local toolchains and crate caches as in ASTRA-005 and ASTRA-007.
The root and bootstrap locks must match. Keep existing app links intact.
The product is universal. Capture the first product before the second
command writes to the same canonical output. Use an empty capture path.

    set -eu
    export EXACT_ROOT="$(cd ../exact004 && pwd -P)"
    export WWN_SMITHAY_BOOTSTRAP="$(cd ../bootstrap007 && pwd -P)"
    export WWN_SMITHAY_ARCHIVE="$(echo "$HOME"/.cargo/registry/cache/*/smithay-0.7.0.crate)"
    export WWN_APPLE_SMITHAY=common-cancel
    export DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer
    export CARGO_BUILD_JOBS=1 CARGO_NET_OFFLINE=true
    test -e "$EXACT_ROOT/apps/wawona" || ln -s "$PWD/apps/wawona-exact3" "$EXACT_ROOT/apps/wawona"
    cargo xtask build ios
    bash "$evidence/capture.sh" ios
    cargo xtask build ipados
    bash "$evidence/capture.sh" ipados
    python3 "$evidence/validate.py"
    for p in ios ipados; do
        scripts/exact3-apple.sh verify simulator ".build/receipts/astra008-final/$p/Wawona.app"
    done

Set evidence to the absolute path of this directory in the evidence
checkout. When multiple archives match, set WWN_SMITHAY_ARCHIVE explicitly.
Use the original build location for verification. The linker map records
absolute archive paths. On a different machine rebuild and verify locally.
Unset WWN_APPLE_SMITHAY for default product builds. For the separate host
probe, WWN_SMITHAY_BOOTSTRAP controls selection.

## Binding

The shared helper runs the pinned Rust bootstrap offline before compiling
and checks the tree again after compiling and at verification. The paths
override is scoped to one cargo rustc invocation in the iOS simulator
backend. Stock quick archives cannot be reused. The existing scratch lock
has two unused patches. Its resolved package list must exactly equal the
committed one. The product backend uses smithay-protocols, not the host
probe feature set. Cargo dep-info must include the verified touch source.
Both archive and executable carry the framework pin, source key and product
commit in the retained WWNExactFrameworkPin record. The map must include
live owned-start, touch-cancel and pin symbols. All linked libwawona.a
members, including Wawona and Smithay, must occur in that archive.
The receipt hashes common.json, libwawona.a, the entire map, executable
and individual XKB files. Keep common.json, libwawona.a and link.map with
each saved bundle. A rebuild can change Rust object filenames even when
the executable bytes match. No stock archive is overwritten.

The first run e25fc84e exited 1 after linking. Non-UTF-8 literal bytes in
the linker symbol section broke a text decode. Revision 3cbca148 decoded
only the object paths. Its two builds exited 0, but 253 member names
changed between runs. The final revision validates the full member set
per saved build. Receipts here are only for the final revision.

## Results

Both final commands exited 0. The arm64 IOSSIMULATOR executable is
16,937,728 bytes, SHA-256
f93082400c1cbb75e5d010d749aa9cba1e25bb7a10873a6d2f1ff82d082aa143.
Each link used 695 members from libwawona.a, including 194 Smithay members.
See products.json for the two actual archive hashes, rlib, maps and
executable identities. The product uses the existing debug backend profile
and Exact core release host. Both bundles passed strict ad hoc signature
verification and compiled evdev pc105 us using only the packaged XKB tree.
Both report UIDeviceFamily [1, 2], minimum 17.0 and SDK 27.3. Xcode 27.3
27C47, macOS 27.2.1 26B131, arm64, Exact Rust 1.100.1, product nightly
and lock hashes in common.json. Existing sibling framebuffer-replace
6643b84073c175f4d3688a3616ae4f5fcd4eb480 had local changes as in ASTRA-007.
No clean sibling reproducibility claim. The final backend reused Smithay
and rebuilt Wawona in 6.81 and 6.09 seconds. The bootstrap CLI still
recompiled several of its own dependencies when switching Cargo contexts.

The two per-target SHA256SUMS files describe the saved local build
directories. Large archives, maps and apps stay there. The top-level
SHA256SUMS covers the published evidence files only. Build excerpts replace
the local checkout path with <repo>. The original stock staging archive
remains 0b28ac75357e2a32b759726315378300c892fb548001f9551421b4fb29570b77.
The default simulator product was not rebuilt in this run.

## Controls and availability

    scratch=$(mktemp -d)
    bash "$evidence/negative.sh" "$scratch/controls"
    bash "$evidence/host/regress.sh" "$scratch/host"
    (cd ../exact005-tests && bash "$evidence/../astra-007/availability.sh" "$scratch/15" 15.0)
    (cd ../exact005-tests && bash "$evidence/../astra-007/availability.sh" "$scratch/16" 16.0)
    (cd ../exact005-tests && bash "$evidence/../astra-007/behavior.sh" "$scratch/behavior")
    (cd ../exact005-tests && bash "$evidence/availability/guard.sh" "$scratch/guard")
    bash "$evidence/availability/menu-final.sh" "$EXACT_ROOT/target/skelios/simulator-wawona-core-release" "$scratch/menu"

Run the 15.0 command separately. Its expected exit is 1. The controls
use the preserved ASTRA-005 iOS bundle, stock archive and Exact test checkout
93020e56fa92c815e833042b2a0d936bb9ef7b74 as negative inputs. All ten
refusals returned 1 with the expected diagnostics. Both intact captures
verified after the second build. The separate macOS wire client again
failed framed cancellation on stock and passed pending, framed, mixed,
slot reuse, release and teardown checks on common. This does not establish
runtime behavior inside the iOS app.

No edits to Exact #9. All six navigation fixtures fail at 15.0 and link
at 16.0. The BACK_GUARDS path without NAV_CHROME in ModalPresent.swift
also requires UINavigationItem.backAction. Chrome.swift uses that API
and UIAction.performWithSender. The actual generated menu hook still
uses UIEditMenuInteraction. Its isolated type check fails at 15.0 and
passes at 16.0 on both SDKs. CALayer and seven Foundation date harness
cases passed. Those checks cannot establish native interaction parity.

A partial availability guard would let guarded Back fall through or
misreport the presence of a menu. Before changing the floor, demonstrate
an older native action path on stock and bound Back items using Exact's
navigation_forms/GuardOnly.swift controls for veto, permitted pop, swipe,
animation and stale action removal. Also test modal and inspector guards,
selection, menu ownership, dismissal and accessibility. No equivalent
15.0 implementation was established here.

## Native execution handoff

Computer Use found no running Simulator. CoreSimulatorService error 61 from
ASTRA-006 remains unresolved. No repeated socket or Xcode permission attempts.
The detached product008 and framework008 checkouts preserve these exact
source revisions. The staged product link points to product008. The local
backend and xtask cache links retain the original build locations. Both
saved apps verified there after the paired run.

On the authorized interactive Mac with CoreSimulator, Xcode test automation
and local sockets, first confirm stock Settings capture. From product008
use the same source profile, archive and toolchain exports above, then:

    export EXACT_ROOT="$(cd ../framework008 && pwd -P)"
    export WWN_EXACT_ROOT="$EXACT_ROOT"
    export WWN_OUTPUT_DIR="${EVIDENCE_DIR:?fresh directory required}"
    export WWN_PROFILE="${REMOTE_PROFILE:?existing remote profile required}"
    saved="$PWD/../apple/.build/receipts/astra008-final"
    WWN_APP="$saved/ios/Wawona.app" scripts/run_ios_xcuitest.sh "$PHONE_UDID" iphone
    WWN_APP="$saved/ipados/Wawona.app" scripts/run_ios_xcuitest.sh "$PAD_UDID" ipad

No new product screenshots, touch, letterbox, rotation, native accessibility
or macOS v54 acceptance. Physical-device target, XKB and signing gates remain
open. The new profile explicitly refuses the device SDK.
