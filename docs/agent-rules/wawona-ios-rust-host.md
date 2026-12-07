# iOS Rust host (Nix-free, zero-local-Xcode)

Canonical lane for a **pure Rust** UIKit + Metal process entry on iOS.
Remote-only product: compositor + own bridge. Not patched ssh / waypipe /
fastfetch / wasm / VMs.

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
- Standalone SDK: `cargo xtask setup-sdk` → `$HOME/.ios-sdks/iPhoneOS.sdk`.

## Device C libs (slim only)

A **compositor** device IPA needs arm64-ios archives for Smithay:

- libwayland
- libxkbcommon
- pixman
- epoll-shim

Place them under `.deps/iphoneos/` with a `slice.json`. Do **not** unblock by
publishing the retired fat GHCR/Nix `iphoneos` slice (ssh, waypipe, ffmpeg,
fastfetch, wasm). Do **not** link sim `.a` files into a device IPA
(`built for iOS-simulator`). Do **not** use `deps get --nix` in this lane.

`deps.lock` today has no real `[slices.iphoneos]` GHCR nar (only
`sha256-local-*` simulator proofs). That is expected under the host-Wayland
pivot until a slim device substrate exists.

## Packaging-only dogfood

Without slim device libs, prove IPA assembly / ldid only:

```bash
cargo xtask setup-sdk
unset SDKROOT
WAWONA_IOS_HOST_SHELL=1 cargo xtask ios-dev
```

This builds `ios-rust-host` alone (UIKit/Metal). It is **not** a compositor
claim and must not be labeled verified Wayland.

## objc2 exception

AGENTS.md still forbids `objc2` for compositor **frame callbacks** (those stay `WWNCore*` poll). This lane uses `objc2` / `objc2-ui-kit` / `objc2-metal` **only** for UIApplication lifecycle and `CAMetalLayer` attachment. Do not grow a second compositor ABI on objc2.

## Exact

Exact Contract Swift hosts remain the Machines/Settings paint path until a Rust Exact host exists. This lane ships the compositor host shell + Metal layer handles via `metal_present_handles()`. ExactUI chrome is a separate migration.

## Commands

```bash
cargo xtask setup-sdk
unset SDKROOT
# Full compositor IPA (needs slim .deps/iphoneos):
cargo xtask ios-dev
# Packaging-only:
WAWONA_IOS_HOST_SHELL=1 cargo xtask ios-dev
# App Store (CI):
cargo xtask ios-staticlib
```

Never export `SDKROOT` into the host shell: host proc-macros would link
macOS objects against `iPhoneOS.sdk` and fail.

## Hard rejects

- Nix / flakes / `deps get --nix` in this lane
- Publishing or linking the retired fat GHCR iphoneos slice
- `WAWONA_IOS_DEPS_SLICE=iphonesimulator` for a shippable device IPA
- Local `xcodebuild` / `.xcodeproj` for `ios-dev`
- Private entitlements / `no-sandbox` in `ios/entitlements.appstore.plist`
- `fork` / `execve` in store-safe feature sets
- Claiming compositor green from `WAWONA_IOS_HOST_SHELL=1`
