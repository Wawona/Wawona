---
name: wawona-host-wayland
description: Host Wayland pivot. Virland-speed macOS, own bridge, forced Vulkan/Zink, nix-less Mac tip, proof/bench fail-closed.
---

# Host Wayland

Read `Wawona/docs/agent-rules/wawona-host-wayland.md` and rule
`wawona-host-wayland` before compositor, present, bridge, or Machines
profile work.

## Commands

```bash
cargo xtask proof mac-rootless
cargo xtask bench mac-present
cargo xtask gfx status
cargo xtask gfx build-kk   # OS 26+
cargo xtask gfx build-mvk  # OS < 26
```

## Layout

| Path | Role |
|---|---|
| `crates/wawona-bridge` | Host transport + shared pool ABI |
| `crates/wawona-guest-agent` | Guest Wayland proxy |
| `Sources/WawonaApple/Present/Rootless*` | macOS NSWindow + CAMetalLayer |
| `.agent-device/test-artifacts/mac-proof/` | Proof PNGs + logs |
| `.agent-device/test-artifacts/mac-bench/` | FPS/latency JSON |
