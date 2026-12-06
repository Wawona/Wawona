# Host-Wayland bridge (product transport)

Authority: `docs/agent-rules/wawona-host-wayland.md`, `docs/bridge.md`.

- Own transport: `crates/wawona-bridge` (control JSON + shared pool), not waypipe-rs.
- Guest: `crates/wawona-guest-agent` proxies Wayland into the bridge.
- Mac proof (fail closed): `cargo xtask proof mac-rootless`; gate: `cargo xtask gate bridge`.
- Rootless present: `RootlessMetalWindow.swift` + `RootlessPresentRouter.swift`; Smithay `CBufferData.window_id` and bridge pool `WWNBridgePopPendingBuffer` → Metal per toplevel. Env: `WWN_ROOTLESS_PRESENT=0` disables; `WWN_BRIDGE_PRESENT=0` skips in-app bridge listener.
- CI: `.github/workflows/host-wayland.yml`. Automation: `Makefile`, `scripts/wawona-bridge/`.

Nix-less Mac tip is planned; full `flake.nix` slimming is a separate change from landing the bridge crate.