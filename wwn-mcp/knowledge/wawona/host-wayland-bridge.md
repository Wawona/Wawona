# Host-Wayland bridge (product transport)

Authority: `docs/agent-rules/wawona-host-wayland.md`, `docs/bridge.md`.

Apple OS longevity: `docs/agent-rules/wawona-apple-os-longevity.md`. Mode B
targets iOS/iPadOS 13.0 through latest; Mode A independently tracks the
verified compliant range. Both require native version-specific visuals and
separate runtime/install qualification.

- Own transport: `crates/wawona-bridge` (control JSON + shared pool), not waypipe-rs.
- Guest: `crates/wawona-guest-agent` proxies Wayland into the bridge.
- Mac proof (fail closed): `cargo xtask proof mac-rootless` (pool harness); `cargo xtask proof mac-rootless-product` after `cargo xtask tip macos` (tip copies Mach-O to `WawonaCompositorHost`; Swift `CompositorHostInProcess` + rootless Metal router; in-app bridge listener + `WWN_ROOTLESS_PROBE` frame seq + desktop PNG). Never run `wawona-bridge-host` beside the product listener on the same `WWN_BRIDGE_CONTROL` sock.
- Rootless present: `RootlessMetalWindow.swift` + `RootlessPresentRouter.swift`; Smithay `CBufferData.window_id` and bridge pool `WWNBridgePopPendingBuffer` → Metal per toplevel. Env: `WWN_ROOTLESS_PRESENT=0` disables; `WWN_BRIDGE_PRESENT=0` skips in-app bridge listener.
- CI: `.github/workflows/host-wayland.yml` checks out `Wawona/exact` at `main`, Linux runs `scripts/wawona-bridge/ci-workspace-stubs.sh` before bridge tests, macOS runs `scripts/wawona-bridge/ensure-mac-tip-ci.sh` (`deps get macosx` + `tip macos --no-launch`), exports `WAWONA_APP_PATH`, then `cargo xtask gate bridge` runs `mac-rootless-product` (fail closed if tip env missing on macOS runners). Automation: `Makefile`, `scripts/wawona-bridge/`.

Nix-less Mac tip is planned; full `flake.nix` slimming is a separate change from landing the bridge crate.