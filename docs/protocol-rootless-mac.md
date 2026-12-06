# Protocol drive: rootless Mac

Track Functional status in `docs/protocol-status.md` (wayland.app).

## First spike (required for Mac rootless)

| Interface | Role |
|---|---|
| `wl_compositor` / `wl_surface` | Surfaces |
| `wl_shm` | CPU buffers → shared pool / IOSurface upload |
| `wl_seat` + pointer/keyboard/touch | Input into focused NSWindow |
| `xdg_wm_base` / `xdg_toplevel` / `xdg_popup` | One NSWindow per toplevel |
| `zxdg_decoration_manager_v1` | SSD vs CSD on Mac chrome |
| `xdg_activation_v1` | Focus |
| `zwp_linux_dmabuf_v1` | IOSurface-backed dmabuf |

Bridge glue is separate from ExactUI. Protocol implementations stay in
`src/core/wayland/`.

## Later

Drive remaining catalog rows Missing/Stub/Partial → Functional without
forking a second compositor stack.
