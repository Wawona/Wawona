# Machine types (host Wayland pivot)

Profiles launch **Wayland apps** via external runtimes + Wawona bridge.

| Runtime | Meaning |
|---|---|
| `apple-container` | Preferred Mac dogfood (OCI Linux on Apple silicon) |
| `utm` | When GPU guest path needed |
| `colima` | Docker-compatible Linux VM |
| `ssh-socket` | Advanced: existing remote Wayland/bridge socket |
| `local` | Local Wayland client on host socket |

Presentation: **rootless** (default macOS: one NSWindow per toplevel) or
desktop (nested compositor in one window).

## Hard rejects

- Native Shell | Virtual Machine | Container | Wasm product kinds
- waypipe-rs as required transport
- User-selectable Vulkan/OpenGL drivers
- Relay / wasm Machines
