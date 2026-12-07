# iOS Rust host (Nix-free, zero-local-Xcode)

Canonical lane for a **pure Rust** UIKit + Metal process entry on iOS.

## Dual mode

| Mode | Command / path | Signing |
|---|---|---|
| Local / TrollStore | `cargo xtask ios-dev` | `ldid` + `ios/entitlements.dev.plist` |
| App Store CI | `cargo xtask ios-staticlib` + XcodeGen `ios/project.yml` + Fastlane | Apple Distribution |

Local day-to-day builds **must not** require `Xcode.app` after `cargo xtask setup-sdk` seeds `$HOME/.ios-sdks/iPhoneOS.sdk`.

## Entry

- Rust: `ios_app_main` in `src/platform/ios_host.rs` (exported as `platform::ios`;
  `feature = "ios-rust-host"`, `target_os = "ios"`). Kept out of
  `src/platform/ios/` so C stubs in that directory stay non-Rust.
- Local bin: `src/bin/wawona-ios.rs`.
- CI trampoline only: `ios/shim.c` (three lines). No product `.swift` / `.m` in this lane.
- Cross libs: GHCR `.deps/iphoneos` via `cargo xtask deps get iphoneos` (not Nix).
  Standalone SDK: `cargo xtask setup-sdk` → `$HOME/.ios-sdks/iPhoneOS.sdk`.

## objc2 exception

AGENTS.md still forbids `objc2` for compositor **frame callbacks** (those stay `WWNCore*` poll). This lane uses `objc2` / `objc2-ui-kit` / `objc2-metal` **only** for UIApplication lifecycle and `CAMetalLayer` attachment. Do not grow a second compositor ABI on objc2.

## Exact

Exact Contract Swift hosts remain the Machines/Settings paint path until a Rust Exact host exists. This lane ships the compositor host shell + Metal layer handles via `metal_present_handles()`.

## Commands

```bash
# One-time SDK seed (may use xcrun once; afterward SDKROOT is standalone)
cargo xtask setup-sdk

# Path crates + C libs from GHCR or WAWONA_DEPS_MIRROR (never --nix in this lane)
export WAWONA_DEPS_MIRROR=${WAWONA_DEPS_MIRROR:-$HOME/.cache/wawona-deps-mirror}
cargo xtask deps get iphoneos   # requires [slices.iphoneos] with a real GHCR nar

# Local ldid IPA (TrollStore / research)
unset SDKROOT   # do not export iOS SDKROOT into host cargo/xtask
cargo xtask ios-dev
# -> target/ios/Wawona-<VERSION>-ios-dev.ipa

# App Store (CI): tag v* runs Ship: iOS Rust host
cargo xtask ios-staticlib
# then xcodegen in ios/ + bundle exec fastlane ios rust_ios_release
```

Dogfood without a device slice: `WAWONA_IOS_DEPS_SLICE=iphonesimulator`
compiles the Rust host against device triple headers, but the final
`aarch64-apple-ios` link needs device archives from `[slices.iphoneos]`
(sim `.a` files fail with `built for iOS-simulator`). Publish that slice
to GHCR (`deps push`) before claiming a green device IPA.

Never export `SDKROOT` into the host shell: host proc-macros would link
macOS objects against `iPhoneOS.sdk` and fail.

## Hard rejects

- Nix / flakes / `deps get --nix` in this lane
- Local `xcodebuild` / `.xcodeproj` for `ios-dev`
- Private entitlements / `no-sandbox` in `ios/entitlements.appstore.plist`
- `fork` / `execve` in store-safe feature sets
- Exporting `SDKROOT` to the host shell (breaks macOS `cargo` / xtask link)
