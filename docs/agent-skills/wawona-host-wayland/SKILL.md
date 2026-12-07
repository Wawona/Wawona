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

## Forced ICD owner (2026-12-07)

- One Rust owner: `wawona_bridge::forced_host_icd_name(os_major)`. xtask
  `gfx status` and `lab fuzzel` call it. Do not write a second
  "MoltenVK first" order or an any-JSON ICD fallback.
- Open conflicts (see `.agent-device/graph/g7-conflicts.toml`): the macOS
  bundle still ships both ICDs while the floor is 14.0 (product decision),
  and Swift `WWNSettingsCBridge` maps a user Vulkan driver choice to the ICD.
  The fix moves the choice into Rust and removes the setting.
- `deps.lock` slices are all `sha256-local-*`. A clean checkout needs
  `WAWONA_DEPS_MIRROR` or Nix until the slices are published to GHCR.
