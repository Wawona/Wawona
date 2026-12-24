# Compilation Guide

Product Apple and Android apps build through **Exact bun hosts** plus
`cargo xtask`. There is no committed `Wawona.xcodeproj` and no root Gradle
product project. Darwin builders still need Xcode 27 (SDK, `swiftc`,
`codesign`). Android builders still need the NDK/SDK Exact's host uses.

What Exact cannot build alone (cross-compiled C libraries, vendored crates)
arrives as prebuilt dependency slices in `.deps/`. `cargo xtask` stages
`libwawona` and sets `WAWONA_LINK_ARGS` for Exact's module link.

`cargo xtask deps get <sdk> --build` builds the slices from the sha256
pins in `deps.sources.toml` (CI: `deps.yml`). The Linux AppImage is
`cargo xtask package appimage`. There is no Nix
([agent-rules/wawona-nix-free-cargo.md](agent-rules/wawona-nix-free-cargo.md)).

## Daily loop

```bash
# Sibling Exact checkout (or EXACT_ROOT=…).
cargo xtask deps get macosx iphonesimulator android src

# Exact Contract chrome + Present (build then launch).
# From Wawona/, `cargo app` / `cargo dev` alias Exact tip macOS
# (same as `cargo xtask run macos`). Cargo shadows a user alias named
# `run`, so do not use plain `cargo run` for the product app.
cargo app
cargo xtask run macos
cargo xtask run ios
cargo xtask run wearos   # Wear AVD + Exact --wear APK + adb launch
cargo xtask run android
# Build only:
cargo xtask build macos
cargo xtask build ios
# Device IPA for Fastlane:
cargo xtask archive ios   # needs EXACT_IDENTITY + EXACT_PROFILE, or unsigned

# Tip for Appium / agent-device
eval "$(WAWONA_TEST_REBUILD=1 cargo xtask tip macos)"
```

Linux agent hosts (no macOS) can still drive an iOS Simulator against a tip
artifact with [agent-sim](https://github.com/Developing-Gamer/agent-sim)
(`wawona-agent-sim-linux`). Exact Apple tip compile still needs Darwin +
Xcode 27 unless a separate Linux builder is proven.


### `cargo app` / `cargo dev` vs `cargo build` / `cargo check`

From `Wawona/`, **`cargo app`** and **`cargo dev`** (see `.cargo/config.toml`)
invoke `cargo xtask run macos`: Exact tip build then launch. That is the
product dogfood path (Exact hosts + `libwawona`). iOS sim and other hosts
still need `cargo xtask run <host>`.

Plain `cargo run` is Cargo's built-in (linux-ui bins need `--features linux-ui`).
It does **not** open the Exact product app.

Plain `cargo build` / `cargo check` on the Rust crate needs no path-vendored
`coreutils` / `waypipe` (both retired from the product graph). Slices stay
`cargo xtask deps get <sdk>` for C substrate when linking Exact tips.

Exact dogfood without xtask:

```bash
cd ../exact
EXACT_APP_DIR=apps/wawona bun host/apple/build.mjs --ios wawona-apple --no-install
# Signed store IPA:
EXACT_IDENTITY=… EXACT_PROFILE=… bun host/apple/build.mjs --device wawona-apple --archive /tmp/Wawona.ipa
```

## Ship

Fastlane `ios beta` / `release` call `gym_ipa`, which runs
`cargo xtask archive <target>` (Exact IPA), then ASC asserts
(`assert_no_loose_dylibs!`, `assert_ipa_has_swift_support!`, …) and Pilot /
deliver. Watch companion is skipped (`WAWONA_SKIP_WATCH=1`) until Exact
embeds `--watchos`.

Android Play: `cargo xtask archive android` → Exact AAB → Fastlane upload.

## Every host (`cargo xtask`)

```bash
cargo xtask build web
cargo xtask build windows      # cargo check on Darwin; MSVC package on Windows
cargo build -p wawona-windows-host --release
# Native present: DWM windows, D3D11 GPU, GDI CPU SHM.
# .\target\release\wawona-windows-host.exe --demo
cargo xtask build linux        # Exact Linux host, headless on macOS
cargo xtask build asteroidos   # host-machine binary
cargo xtask build wearos       # Android Canvas APK with the watch manifest
cargo xtask test all           # every ALL_TARGETS host, then a summary
```

`cargo xtask test all` also builds macos, ios, ipados, tvos, visionos, watchos, and android.

## Requirements

- Apple Silicon Mac on macOS 27, Xcode 27 (SDK 27)
- Sibling Exact checkout with Bun
- Rust from `rust-toolchain.toml`
- Product Exact iOS floor **17.0** (Exact host). See
  [agent-rules/wawona-ios-min-os.md](agent-rules/wawona-ios-min-os.md)
- `TEAM_ID` / match profiles for device archive
- `deps get --build` needs only the slice's clang (Xcode SDK or Android NDK)

## Exact Present

`apps/wawona/modules/apple/Present.swift` registers `wayland-present`.
Contract Focus/Start on a running machine mounts it
(`testId="wwn.compositor.surface"`). `libwawona` links when `cargo xtask tip` / `build` stages
`host.macos.link` / `host.ios.link` into `.build/exact-wawona-app/app.json`
from `prepare_link` (Exact reads the manifest, not `WAWONA_LINK_ARGS` alone).

macOS `--compositor-host`: `cargo xtask tip macos` copies the tip Mach-O to
`Contents/MacOS/WawonaCompositorHost` and stages `scripts/exact-staging/modules/apple/`
(Swift accessory host + rootless Metal router). The main binary execs the helper; the helper
runs `CompositorHostInProcess` in-process (fail closed). Rust `wawona-macos-compositor-host`
remains for direct `cargo build --bin` proofs.

## Retired

- `Wawona.xcodeproj` / XcodeGen
- Root Gradle / `android/app` Compose product host
- Opening Xcode or Android Studio as the product authoring surface
