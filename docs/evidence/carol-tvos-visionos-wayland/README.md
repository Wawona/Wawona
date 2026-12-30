# carol/tvos-visionos-wayland evidence

## What works

| Platform | Build | Present | Input |
|----------|-------|---------|-------|
| tvOS Simulator 27.2 | Tip app + `libwawona_tv_vision_tip.a` for `aarch64-apple-tvos-sim` | Yes. Metal blit of tip frame (`present gen=1 320x240`, teal checker + red corner). Screenshot: `tvos-tip-present.png` | Tip `UIPress` bridge logs Select/Menu/arrows. Product `GameControllerBridge` already maps Siri Remote into compositor virtual pointer (unchanged shared file). |
| visionOS Simulator | Tip staticlib + `WawonaVisionTip` **build succeeded** for `xrsimulator` (arm64). | Runtime present blocked: SurfBoard (system shell) exits -9 on launch after erase/reboot. Screenshot is black. Build proof stands. | Tip `UIHover` + tap bridge maps gaze/pinch (new visionOS-only file). |

Product Nix attrs already exist: `wawona-tvos-app-sim`, `wawona-visionos-app-sim`,
`wawona-tvos-sim-backend`, `wawona-visionos-sim-backend`. Full product closure
was not finished in this run (disk / wall time). Tip proves the present path
without waiting on ANGLE/iland/crate2nix.

## Screenshots

- `tvos-tip-present.png`: tip compositor Metal present on Apple TV 4K (4th gen) sim.
- `visionos-tip-present.png`: black frame while SurfBoard is crashing; rebuild/launch once SurfBoard is healthy.

Reproduce:

```bash
export DEVELOPER_DIR=/Applications/Xcode-27.2.app/Contents/Developer
./Tests/tvos-visionos-wayland/scripts/prove.sh tvos
./Tests/tvos-visionos-wayland/scripts/prove.sh visionos
```

## visionOS SurfBoard note

`xcodebuild -downloadPlatform visionOS` completed (runtime `xrOS-27-2`).
`WawonaVisionTip` links and validates. On this cloud Mac, `simctl launch`
fails with `FBSOpenApplicationServiceErrorDomain` code 5 because SurfBoard
exits -9 even after erase/reboot. Treat present as deferred for environment
health, not as a tip compile gap.

## Deferred

- Schema `Target::Tvos` admission (see `SCHEMA-CHANGE.md`). Not edited.
- Product Smithay `WWNCore*` + iland Mode A present on tvOS/visionOS via Nix
  (`nix build .#wawona-tvos-app-sim` / `.#wawona-visionos-app-sim`).
- Tip SHM pool SCM_RIGHTS fd passing (wire client commit currently synthesizes
  the tip checker when the pool fd is missing).
- tvOS Menu short-press vs app-exit policy; Play/Pause media keys.
- visionOS multi-window / volumetric scenes; spatial hand mesh; full product
  gaze pointer through `SeatForwarder` on shared present hosts.
- Device SDK signed archives / IPA (sim proof only here).
- Exact UI / Contract chrome (locked paths). No Exact edits.

## Parallel work: files others also touch

### Intentionally not edited (team locks)

- `modules/schema/src/local*`
- `modules/schema/src/codegen/windows.rs`
- `contract/cli/tests/preflight/local.rs`
- Exact: `host/trials/watchos/**`, `apple/src/watch_projection.rs`,
  `android/hybrid/**`, `docs/wearos-*`, watch-row Contract parts
- `crates/wawona-windows-host/**`, `.github/workflows/wear-*.yml`
- Branches: eifel/*, gerard/*, astra/*, agy/*, ben/watch*, ben/wear*, ben/asteroid*

### New files only (this branch)

- `Tests/tvos-visionos-wayland/**`
- `Sources/WawonaApple/Input/TvOS/TvOSPressSeatBridge.swift`
- `Sources/WawonaApple/Input/VisionOS/VisionOSGazePinchSeatBridge.swift`
- `docs/evidence/carol-tvos-visionos-wayland/**`

### Shared-file edits

None in product present/compositor shared paths. Tip hosts and input bridges
are additive platform-specific files. Wire them into xcodegen product targets
in a follow-up when coordinating with Astra/Ben Apple work.

## Gerard / Eifel (context)

- Gerard: Windows embedded host/input (`gerard/*`, PRs around #256 / #296 stack).
  Presenter embed + seat inject on Windows. Orthogonal to Apple TV / Vision.
- Eifel: Wear OS Exact product APK (`eifel/wear-product-apk`). Density / native
  buttons. Orthogonal. ChatGPT MacBook Air conversation: not available in this
  cloud checkout or user skill store; ask Eifel directly if that history is needed.
