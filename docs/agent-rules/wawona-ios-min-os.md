# iOS minimum OS and latest SDK

## Owner decision (2026-12-07)

- **iOS / iPadOS floor: 13.0** on every channel (App Store, TrollStore
  `.tipa`, Sileo `.deb`).
- **macOS floor: 26.0.** macOS ships KosmicKrisp only (no MoltenVK in the
  macOS bundle).
- Always build against the latest SDK (Xcode 27). Never downgrade the SDK.

## Where the floor stands today

| Layer | Floor | Status |
|---|---|---|
| Rust slices (`xtask/src/slices.rs`: `iphoneos`, `iphoneos-modeb`, `iphonesimulator`) | 13.0 | done |
| Mode B demo tipa (`xtask/src/package.rs`) | 13.0 | done |
| macOS slice + Exact `apps/wawona/app.json` `host.macos.minimumOS` | 26.0 | slice done; Exact edit pending in the Exact repo |
| Exact iOS host (`apps/wawona/app.json` `host.ios.minimumOS`) | 17.0 | **gap** |

Why 13.0 is reachable: the floor targets jailbroken Mode B Wawona (tipa and
Sileo debs ship Mode B built in), which has no App Store minimum. Building
without full Xcode removes the Xcode-project limit. iPhoneOS SDK 27.2
`clang -mios-version-min=13.0` and `swiftc -target arm64-apple-ios13.0` both
emit `minos 13.0` (measured 2026-12-07).

| Builder | Floor today |
|---|---|
| `cargo xtask ios-dev` (clang + SDK + ldid, no xcodebuild) | 13.0 binary and plist (plist stamped from the slice) |
| `cargo xtask package ios-mode-b` (shipping tipa/debs) | 17.0: built through the Exact host, `Depends: firmware (>= 17.0)` |
| `xtask/src/artifact/ios.rs` gate | expects 15.0; flip Mode B / Sileo to 13.0 when the packager does |

The store IPA and the shipping Mode B packages still floor at 17.0 until
Exact is ported or Mode B packaging moves onto the Xcode-free path. Exact pins iOS 17 in
`host/apple/intents.mjs` (`floor = { ios: 17, macos: 14 }`, App Shortcuts),
defaults `MinimumOSVersion` / asset catalogs to 17.0 (`build.mjs`,
`assets.mjs`, `car.mjs`), and has about 107 `@available` / `#available`
guards for iOS 14-17 in its Swift sources. Do not claim an iOS 13 IPA until
those land and an iOS 13 device or simulator runs Machines Start to Present.

## Vulkan ICD (no picker)

Rust `settings_catalog::forced_vulkan_icd` owns the choice
(`wawona_bridge::forced_host_icd_name`): KosmicKrisp on OS 26 and up,
MoltenVK below. macOS, iOS and visionOS expose Vulkan on/off only
(`auto` / `none`). Stored legacy picks (`kosmickrisp`, `moltenvk`,
`swiftshader`, `system`) still validate and resolve to the forced ICD.
Swift reads it through `wawona_settings_forced_vulkan_icd`. Simulator keeps
SwiftShader. `cargo xtask artifact graphics` fails a macOS bundle that lacks
KosmicKrisp or carries MoltenVK.

## Build contract

- `cargo xtask deps get` / `backend` stage `.deps` + `.build/backend` for Exact
  `WAWONA_LINK_ARGS`. No Nix (`wawona-nix-free-cargo`).
- tvOS, watchOS and visionOS keep their Exact host deployment targets.
- Mode B tipa/deb: Exact or `cargo xtask package` over Exact device build;
  ldid on the Exact `.app`. `Depends: firmware (>= 13.0)` once Exact ships 13.

## Distribution channels

Exact IPA is the Mode A store path. TrollStore / Sileo Mode B remain separate
artifacts from `cargo xtask package`, never mixed into ASC uploads.

## Verification

Audit Exact IPA load commands and ASC asserts (`assert_no_loose_dylibs!`,
`assert_ipa_has_swift_support!`). Exercise Machines Start to Present surface
(`wwn.compositor.surface`) on the lowest supported simulator or device.

## Ownership

Toolchain: `wwn-toolchain`. Graphics: `iLand`. Chrome: Exact. Glue: Wawona
`cargo xtask` + Present module. Relay stays Rust.
