# Apple verification handoff, 26 December 2026

The four commits ending at astra/apple-001 (31642ad8) remain intact.
Work continues on astra/apple-002. The original #257 source 323e19d1
pinned bcbc6b83ea8efe70fb3832fdf91ab2253826474b. Commit 9e7c49c6
corrected that local manifest to the 037 framework revision
26bc873f4128e42d4b4ea964e809fdea25fac940. The original 037 images are unchanged.

## Simulator evidence

Xcode 27.3 (27C47), SDK 27.3, arm64 iOS 27.2 (24B8117). Use the shared
WawonaProductUITests scheme under Tests/ios-xcuitest. Run the two tests
separately on each existing simulator. Xcode's own test service can install
the test host even when the shell cannot access CoreSimulator.

| Test | iPhone 17 | iPad Pro 11-inch M5 |
| --- | --- | --- |
| StockUIKitProbe/testSettingsNavigation | General tapped, About found | General tapped, About found |
| UIKitReferenceProbe/testSidebarSearch | System Back, native search accepted Desktop | Native sidebar search accepted Desktop |

Original PNGs and selected console lines are in evidence/astra-003.
Run `(cd docs/evidence/astra-003 && shasum -a 256 -c SHA256SUMS)`.
The iPhone detail capture comes from the initial attempt before the test
followed Back. The successful runs captured the list before entering text.
Only the lab lifecycle was adapted from the local UIKit reference source
(SHA256 e40d5b028ab6b9572a886c4739b89d90c7d1394e7014de32380a2cd34a4ca0a9).
The old app delegate trapped at UIApplicationEvaluateRuntimeIssueForNoSceneLifecycleAdoption.
The lab's search callback is empty. Text entry proves focus and typing only.
None of these screenshots show the Wawona product.

## Authorized execution boundary

The shell selected /Applications/Xcode.app/Contents/Developer.
Both implicit and explicit developer directory selection returned CoreSimulator
error 61. Computer Use could not resolve Simulator. The shell denied AF_UNIX
bind with EPERM. Xcode test execution alone does not provide the host-side
client or install the independently built Wawona bundle.

Use the signed-in Mac developer session with ordinary CoreSimulator access,
an allowed local Unix listener and GitHub DNS. No privilege or SIP change.
Keep the existing isolated sibling Exact worktree with apps/wawona pointing
at this checkout's apps/wawona-exact3. Use one job and one simulator at a time.
From the clean Wawona worktree run:

    export DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer
    export CARGO_BUILD_JOBS=1
    xcrun simctl list devices available
    scripts/exact3-apple.sh preflight simulator
    env -u XDG_RUNTIME_DIR cargo test --offline --lib --no-default-features --features profile-store-safe-remote owned_shm_
    cargo xtask build ios
    scripts/exact3-apple.sh verify simulator

Use dedicated booted simulators with the real remote machine already configured.
Set WWN_PROFILE to its unique visible name. The fixture only tests local SHM.
Use the actual UDIDs shown by simctl if they differ from the recorded ones.

    scripts/run_ios_xcuitest.sh 7431A623-1860-4D2F-971D-D91FEE812CB9 iphone
    scripts/run_ios_xcuitest.sh 6D1C1120-90BA-412D-AC0B-1B654F4AED0A ipad

Keep the build receipt, hashes, logs, images and result bundles with the run.
Inspect and redact private data before publishing. Repeat the UI comparison
in both appearances, at narrow width, with Dynamic Type and landscape. Check
selection, system Back, hidden controls and focus. Cancel, letterbox rejection,
multitouch, physical deployment and macOS regression remain separate gates.

## Pin and availability checks

A minimal simulator Mach-O linked the production pin static using the 27.3 SDK.
The marker changed with the pin. Preflight rejected a different checkout.
Verification rejected the old linked marker, device/simulator mismatch,
missing receipt and stale receipt. A fixture is not a product receipt.
The marker identifies the Rust archive's declared Exact pin. The source check
binds the actual tracked checkout before and after the Exact build.
A fresh product link and independent receipt check are still required.

The app manifest declares 17.0. Exact apple/tool/src/build/swift_link.rs
deployment_target passes a 16.0 floor to apple/stamp/src/plist.rs minimum_os.
The SDK could link a minimal simulator probe at 15.0. Separate type checking
rejected UIEditMenuInteraction and UICalendarView at 15.0. Audit selected
sources including GlyphTextView.swift, TextSelection.swift and DatePicker.swift.
An availability split must isolate delegate conformances and stored types too.
A responder-chain UIMenuController path needs selection, custom actions and
dismissal tests. A UIDatePicker fallback needs empty-value, calendar, zone,
range and disabled-day tests. Range alone cannot express arbitrary excluded days.
Audit archive minimums before lowering any host floor. No minimum was changed.

## Android admission only

Exact check android returned 0 in an isolated copy of the #257 contract with
#281 (87ce8ac257ae10195016d36ea37ceb5a3dd04c30) Android module blobs
WawonaPresent.kt 13130cec6918ec37d71b13a7f8340766509bb06d and
SharedNativeShm.kt cadfc1f147296eb1b55036b618d83e6699a15fb0.
Both Git blob hashes matched. The unmodified #257 tree lacks those sources.
JNI, proof configuration generation and device execution stay with Android.
