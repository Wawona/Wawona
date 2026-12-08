# iOS product host (Exact, no objc2)

Canonical Apple process entry is the **Exact** host tip. Wawona's Rust crate
is compositor + domain (`libwawona.a` / `WWNCore*` poll). Never add `objc2`,
`wgpu`, or a Rust UIKit `main` in this repo.

## Product frame (remote-only)

Wawona on device is a **Wayland compositor host** that remotes desktop Linux
(own bridge). Not an in-app ports catalog.

| Keep | Drop |
|---|---|
| Smithay compositor + Exact host + own bridge | Patched ssh / waypipe / fastfetch / zsh ports as product surface |
| App Store Mode A remoting | Wasm Runtime, VM, container Machines kinds |
| Slim C for Smithay: libwayland, libxkbcommon, pixman, epoll-shim | Fat GHCR/Nix `iphoneos` slice; `objc2` UIKit host |

## Dual mode

| Mode | Command / path | Signing |
|---|---|---|
| Local tip / dogfood | `cargo xtask tip ios` / `cargo xtask build ios` | Exact / sim |
| Compositor archive | `cargo xtask ios-staticlib` | Linked by Exact / Fastlane |
| Retired | `cargo xtask ios-dev` | Refused (was objc2 UIKit IPA) |

Local day-to-day builds may still use `cargo xtask setup-sdk` for a standalone
`$HOME/.ios-sdks/iPhoneOS.sdk` when building `ios-staticlib` without Xcode.app.

## Entry

- **Process `@main` / windows / Metal:** Exact Apple host (sibling Exact
  checkout). Never `src/platform/ios_host.rs`, never `src/bin/wawona-ios.rs`,
  never `ios/shim.c`, never feature `ios-rust-host`.
- **Compositor ABI:** hand-written `WWNCore*` (`src/ffi/c_api.rs`). Poll model.
- **Domain:** UniFFI. Not frame callbacks.
- Features for the staticlib: `smithay-protocols` (no `coreutils`, no waypipe
  unless an Exact product lane opts in).

## Device archive gate (slim substrate)

`aarch64-apple-ios` link needs **device** archives. Sim `.a` files fail with
`built for iOS-simulator`.

Smithay still hard-depends on libwayland / libxkbcommon / pixman /
epoll-shim, so there is no honest "host-shell-only" archive until those are
optional or a slim device substrate exists.

`deps.lock` carries a **slim** `[slices.iphoneos]` as `sha256-local-*` (mirror
blob), not the retired fat GHCR/Nix world. Keep-set: libwayland, xkbcommon,
pixman, epoll-shim, libffi, expat, zlib, iland-userland. No ssh / waypipe /
ffmpeg / wasm.

```bash
export WAWONA_DEPS_MIRROR=${WAWONA_DEPS_MIRROR:-$HOME/.cache/wawona-deps-mirror}
cargo xtask deps slim-iphoneos   # verify / unpack slim only
unset WAWONA_IOS_DEPS_SLICE SDKROOT
cargo xtask ios-staticlib        # libwawona.a for Exact
cargo xtask tip ios              # product tip
```

`deps get --nix iphoneos` is **forbidden** (fat substrate). Never
`WAWONA_IOS_DEPS_SLICE=iphonesimulator` for a shippable device archive.

## No objc2

AGENTS.md forbids `objc2` / `cocoa` for the product crate. Exact owns Apple
UI and `CAMetalLayer`. Present stays `WWNCore*` poll. Do not reintroduce
`objc2*` / `wgpu` / `raw-window-handle` as a second host path.

## Commands

```bash
cargo xtask setup-sdk            # optional standalone SDK for ios-staticlib
unset SDKROOT                    # do not export iOS SDKROOT into host cargo
cargo xtask ios-staticlib        # -> target/aarch64-apple-ios/release/libwawona.a
cargo xtask tip ios              # Exact product tip
```

Never export `SDKROOT` into the host shell: host proc-macros would link
macOS objects against `iPhoneOS.sdk` and fail.

## Hard rejects

- `objc2` / `objc2-ui-kit` / `objc2-metal` / `wgpu` in the Wawona product crate
- Rust UIKit process entry (`ios_host`, `wawona-ios`, `ios/shim.c`)
- Nix / flakes / `deps get --nix` in this lane
- Publishing or depending on the retired fat GHCR/Nix `iphoneos` slice
- `WAWONA_IOS_DEPS_SLICE=iphonesimulator` for device ship
- Private entitlements / `no-sandbox` in store entitlements
- `fork` / `execve` in store-safe feature sets
- Exporting `SDKROOT` to the host shell (breaks macOS `cargo` / xtask link)
