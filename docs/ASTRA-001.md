# Apple convergence review

Snapshot from GitHub PR metadata. Base is the reported PR base SHA, not a proven merge base. Reconcile the interfaces below before replay. Text conflicts remain unmeasured until the objects are available locally.

| PR | Head | Base | Responsibility and gate |
|---|---|---|---|
| Exact #2 | `26bc873f4128e42d4b4ea964e809fdea25fac940` | `040fb9ae6c0775eb124309e387b815b4a0767720` | Framework baseline. Preserve UIKit and AppKit v54. |
| Exact #3 | `e7abe9d7a231bafac10007bb972b05275a495d9a` | `75bdb420d9406ffa33b0328dfd855e8c7a7094ab` | GTK module and app worker. Reconcile worker ABI before product #258. |
| Exact #4 | `adb8ac1e0bf33f5dd8af517146f1321a31a719a2` | `75bdb420d9406ffa33b0328dfd855e8c7a7094ab` | Qt Quick watch host. Keep provider and profile data in product #278. |
| Exact #5 | `1342cf3abfaa40e21c12c6c98e6d11921da5de8e` | `fc0a6b169737457aa6c69f2273b056a2aad2369b` | Wear geometry and controls. Recheck shared Android host against phone and tablet. |
| Exact #7 | `ad05d6d434de4e95d33581c97669ef8b73fb6c1c` | `75bdb420d9406ffa33b0328dfd855e8c7a7094ab` | Web semantic accent and forced colors. Recheck #260 in browser. |
| Wawona #257 | `323e19d1ba4ff41b5faf3241a78ca85f199f0e7d` | `353ce5a0c8cf7f1fe40bcca2b94479058efd78d1` | Product baseline. Owns Contract, Rust domain, bridge and native module. |
| Wawona #258 | `31e6d55ad4114deb158e031c3a5f76377f50114f` | `40d6ff425b7137fad5083d8e19b9ade5e0574d71` | Linux product. Reconcile app manifest, worker data shapes and module exports after Exact #3. |
| Wawona #260 | `3d85c42a909056600b8d578fd94747c4c981732c` | `1d60412135635341837a82720fd02f6baad29656` | Read-only web transport. Keep credential checks separate from local socket ownership. Recheck Exact #7. |
| Wawona #265 | `0b651f01be91a5de286c3d830b24e6c47cfb648e` | `e34b8c6aeeee2efb5a6dd187c1b3b5acd0d9efa2` | Proof only. Evidence pins Exact 8a8d8cc01b86f0bf3774494d80c5629945def157. Rerun on #5 before promotion. |
| Wawona #269 | `432547919bc2ab62e02bde73ec3d68576bece57c` | `1d60412135635341837a82720fd02f6baad29656` | Land acknowledged overrides first. Resolve Contract mutation state and Rust persistence together. Test rejection and retry. |
| Wawona #270 | `08c594650560f88ef5634534a2983ea936158d1b` | `2e624ed50819f959ce5890cb47c84105f776b25e` | Lab only. Keep #259 policy base and receipt verifier separate from product builds. |
| Wawona #278 | `36f9b797d26b34171fb0b3434b645faac3535459` | `88a51169167140615aab2485adc9cd0dd8765880` | Requires #275 and Exact #4. Keep read-only provider in product. Check frame ownership against #260. |
| Wawona #279 | `0187f3e70666c0cefe8c38c06b068a0a648227ed` | `5e7d83bf072ee1ec449df7bb45632f5d48362e96` | Requires Android native startup base. Reconcile runtime admission, XKB and Rust surface lifetime. Keep proof opt-in. |
| Wawona #281 | `87ce8ac257ae10195016d36ea37ceb5a3dd04c30` | `0187f3e70666c0cefe8c38c06b068a0a648227ed` | Requires #279. Preserve single-contact limits. Recheck input routing and surface teardown. |

## Proposed replay

1. Create separate integration/astra-001 branches from Exact #2 and Wawona #257. Keep #270 on its own #259 stack.
2. Replay framework deltas #3, #4, #5, #7 individually against Exact #2. Check their native demos after each. Record the resulting immutable pin separately from historical receipts.
3. Apply Wawona #269 and test ack failure before touching platform profiles. Stage Apple runner and owned SHM changes separately. Reconcile the Android startup base before #279, then #281.
4. Replay #258, #260 and #278 separately after checking their bases and transporting only missing dependencies. Keep #265 as evidence. Re-run proofs at the final pair before promotion.

## Verification boundary

Use Tests/ios-xcuitest/README.md on dedicated simulators. Treat the local exit file and SHA256SUMS as raw evidence only. Lab dispatch and independent hosted verification remain pending. Invalidate linked product on ABI, archive, resource, manifest or Contract changes. Never cache UI sessions as build results.

Finder exposed an outline with expandable groups and selected row. System Settings exposed a split group with selected sidebar list row and a search field outside the scrolling list. UIKit reference source uses tiled double column, primary navigation controller, large titles and persistent search. Live mobile comparison is outstanding.

## Local evidence, December 26

Xcode 27.3 (27C47), iPhoneOS and iPhoneSimulator SDK 27.3. Base #257
323e19d1 and Exact #2 26bc873f. Original simulator executable SHA256
862c0712df3eda9377a453fd2a6e1ba58e00925680a784558e00983afbb118bd.
The checks below use historical captures, not a fresh device session.

    (cd docs/evidence/exact3-037 && shasum -c SHA256SUMS)
    swiftc Tests/ios-xcuitest/VerifyFrames.swift -o /tmp/verify-frames
    /tmp/verify-frames docs/evidence/exact3-037 iphone
    /tmp/verify-frames docs/evidence/exact3-037 ipad
    xcodebuild build-for-testing -project Tests/ios-xcuitest/WawonaXCUITest.xcodeproj -scheme WawonaProductUITests -destination 'generic/platform=iOS Simulator' CODE_SIGNING_ALLOWED=NO
    env -u XDG_RUNTIME_DIR cargo test --offline --lib --no-default-features --features profile-store-safe-remote owned_shm_

16 hashes and 8 samples matched. Swapping green for red returned exit 1.
The test bundle built. CoreSimulatorService refused simctl (61). Xcode
reported a 27.2 iPad Pro 11-inch M5 but no interaction evidence was obtained.
The Rust command exited 101. Registry round trip passed. Private directory
rejection checks reached the valid bind, which failed with EPERM. Independent
AF_UNIX bind probes failed in the checkout, /tmp and the default temp directory.
Retest exclusive bind and unlink on a host permitting Unix listeners.

Exact CLI check passed ios, macos and web, failed android (missing Android
presenter in pinned product). Exact stamp rejected 15.0 against its 16.0
minimum. Original product manifest retains 17.0 pending framework support.
Packaging runs interrupted under resource pressure. No signing, physical
device, macOS launch, interactive UI comparison or hosted verification claim.
The #270 verifier accepts only orchestration_policy_only with policy.log and
tests.log. Add a distinct typed Apple scope there before consuming raw results.
