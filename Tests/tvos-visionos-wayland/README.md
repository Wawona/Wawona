# tvOS / visionOS Wayland present tip

Lab harness for Mode A Wayland present on Apple TV and Apple Vision Pro
simulators. Product Nix attrs (`wawona-tvos-app-sim`,
`wawona-visionos-app-sim`) remain the store path. This tip proves the
compositor socket, SHM client attach, Metal blit, and platform input mapping
without waiting on the full product closure.

## Layout

| Path | Role |
|------|------|
| `tip-compositor/` | Rust Wayland server (`wayland-server`) + C ABI |
| `shm-client/` | C `wl_shm` client that paints a known ARGB pattern |
| `hosts/` | UIKit tip apps for tvOS and visionOS |
| `project.yml` | xcodegen project for both tip apps |
| `scripts/prove.sh` | Build, install, launch, screenshot |

## Build (simulator)

```bash
export DEVELOPER_DIR=/Applications/Xcode-27.2.app/Contents/Developer
./Tests/tvos-visionos-wayland/scripts/prove.sh tvos
./Tests/tvos-visionos-wayland/scripts/prove.sh visionos
```

## Input mapping (tip)

### tvOS (Siri Remote / focus)

| Host event | Wayland seat |
|------------|--------------|
| Touch surface drag (microGamepad dpad) | `wl_pointer` motion |
| Select / A | `wl_pointer` button left |
| Menu (short) | `wl_keyboard` Escape (deferred: app-exit vs client) |
| Arrow / focus engine presses | `wl_pointer` nudge or arrow keys |
| Play/Pause | deferred |

`GameControllerBridge` already maps extended/micro gamepad into
`WWNCompositorView_ios` virtual pointer. Tip host also installs
`TvOSPressSeatBridge` for `UIPress` when GameController is absent.

### visionOS (window / gaze / pinch)

| Host event | Wayland seat |
|------------|--------------|
| Indirect pointer (gaze) move | `wl_pointer` motion |
| Pinch / tap (primary) | `wl_pointer` button left |
| Multi-window scene resize | `wl_output` mode + configure (product path) |
| Spatial hand tracking mesh | deferred |

## Schema admission (not changed here)

Exact `modules/schema/src/local.rs` still has
`Target::Windows | Target::Tvos => false` in provider pick. Tip Wayland
present does not need that admission. Exact change needed (when schema owners
greenlight) is documented in
`docs/evidence/carol-tvos-visionos-wayland/SCHEMA-CHANGE.md`. Do not edit
schema / Contract / watch-wear / Windows host paths from this tip.

## Parallel work: do not touch

See evidence README + PR body. This tip lives under
`Tests/tvos-visionos-wayland/` and new platform-only files under
`Sources/WawonaApple/Input/{TvOS,VisionOS}/`.
