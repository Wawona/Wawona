# iOS Rust host (Nix-free, zero-local-Xcode)

Canonical lane for a **pure Rust** UIKit + Metal process entry on iOS.

## Product frame (remote-only)

Wawona on device is a **Wayland compositor host** that remotes desktop Linux
(own bridge, waypipe-class). Not an in-app ports catalog.

| Keep | Drop |
|---|---|
| Smithay compositor + ExactUI (later) + own bridge | Patched ssh / waypipe / fastfetch / zsh ports |
| App Store Mode A remoting | Wasm Runtime, VM, container Machines kinds |
| Slim C for Smithay: libwayland, libxkbcommon, pixman, epoll-shim | Fat GHCR/Nix `iphoneos` slice (ffmpeg, libssh2, openssl-for-waypipe, …) |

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
- Features: `smithay-protocols,ios-rust-host` (no `coreutils`, no waypipe).
- Standalone SDK: `cargo xtask setup-sdk` → `$HOME/.ios-sdks/iPhoneOS.sdk`.

## Device IPA gate (slim substrate)

`aarch64-apple-ios` link needs **device** archives. Sim `.a` files fail with
`built for iOS-simulator`.

Smithay still hard-depends on libwayland / libxkbcommon / pixman /
epoll-shim, so there is no honest "host-shell-only" IPA until those are
optional or a slim device substrate exists.

`deps.lock` carries a **slim** `[slices.iphoneos]` as `sha256-local-*` (mirror
blob), not the retired fat GHCR/Nix world. Keep-set: libwayland, xkbcommon,
pixman, epoll-shim, libffi, expat, zlib, iland-userland. No ssh / waypipe /
ffmpeg / wasm.

```bash
export WAWONA_DEPS_MIRROR=${WAWONA_DEPS_MIRROR:-$HOME/.cache/wawona-deps-mirror}
cargo xtask deps slim-iphoneos   # verify / unpack slim only
unset WAWONA_IOS_DEPS_SLICE SDKROOT
cargo xtask ios-dev              # device IPA (Mach-O platform 2)
```

`deps get --nix iphoneos` is **forbidden** (fat substrate). Sim `.a` files
are platform 7 and refuse device link. Never `WAWONA_IOS_DEPS_SLICE=iphonesimulator`
for a shippable device IPA.

## objc2 exception

AGENTS.md still forbids `objc2` for compositor **frame callbacks** (those stay `WWNCore*` poll). This lane uses `objc2` / `objc2-ui-kit` / `objc2-metal` **only** for UIApplication lifecycle and `CAMetalLayer` attachment. Do not grow a second compositor ABI on objc2.

## Exact

Exact Contract hosts remain Machines/Settings paint until that port lands.
This lane ships the compositor host shell + Metal layer handles via
`metal_present_handles()`. ExactUI follow-ups are deferred separately.

## Commands

```bash
# One-time SDK seed (may use xcrun once; afterward SDKROOT is standalone)
cargo xtask setup-sdk

unset SDKROOT   # do not export iOS SDKROOT into host cargo/xtask

# When a slim [slices.iphoneos] exists:
# cargo xtask deps get iphoneos
cargo xtask ios-dev
# -> target/ios/Wawona-<VERSION>-ios-dev.ipa

# App Store (CI): tag v* runs Ship: iOS Rust host
cargo xtask ios-staticlib
# then xcodegen in ios/ + bundle exec fastlane ios rust_ios_release
```

Never export `SDKROOT` into the host shell: host proc-macros would link
macOS objects against `iPhoneOS.sdk` and fail.

## Hard rejects

- Nix / flakes / `deps get --nix` in this lane
- Publishing or depending on the retired fat GHCR/Nix `iphoneos` slice to
  "green" device IPA
- `WAWONA_IOS_DEPS_SLICE=iphonesimulator` for device ship
- Local `xcodebuild` / `.xcodeproj` for `ios-dev`
- Private entitlements / `no-sandbox` in `ios/entitlements.appstore.plist`
- `fork` / `execve` in store-safe feature sets
- Exporting `SDKROOT` to the host shell (breaks macOS `cargo` / xtask link)
- Re-adding coreutils / waypipe / wasm features to this lane for App Store
