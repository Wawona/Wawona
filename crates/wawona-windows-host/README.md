# wawona-windows-host

Native Windows present for host Wayland. Guests commit SHM through the same
`wawona-bridge` control socket and shared pool the macOS rootless presenter
uses. Each surface becomes a DWM `WS_OVERLAPPEDWINDOW`.

- GPU: D3D11 hardware, then WARP. The host uploads BGRA SHM and draws a
  textured quad into a flip swap chain.
- CPU: GDI `StretchDIBits` of the same BGRA SHM.

The full Smithay compositor still needs a Unix Wayland backend. This host is
the Windows present path.

```powershell
cargo build -p wawona-windows-host --release
.\target\release\wawona-windows-host.exe --demo
```

`--demo` is an in-process guest. It opens two toplevels: surface 1 on D3D11
and surface 2 on GDI SHM. Without `--demo`, the host waits for a guest on
`%LOCALAPPDATA%\Wawona\wawona-bridge.sock`.

The host also opens a Wayland display at `%LOCALAPPDATA%\Wawona\wayland-0`.
`wawona-wayland-client` connects there, creates an xdg toplevel, and commits
wl_shm frames. The host advertises `wl_shm` formats at bind, plus `wl_seat`
and `wl_output`. It forwards pointer motion, buttons, keys, and modifiers
from the DWM window. Resizing the window sends a new xdg configure, and the
lab client commits a buffer of that size. Destroyed objects get
`wl_display.delete_id`. Windows AF_UNIX cannot pass the pool file descriptor
or the keymap fd, so both sides use the file in `WWN_WAYLAND_SHM` (default
`wayland.shm` beside the socket) and the lab client reads the raw key code.

```powershell
.\target\release\wawona-windows-host.exe
.\target\release\wawona-wayland-client.exe
```

| Flag / env | Role |
|---|---|
| `--present auto\|gpu\|cpu` | `auto` uses GPU for surface 1 and CPU SHM for surface 2 |
| `WWN_BRIDGE_CONTROL` | AF_UNIX control socket |
| `WWN_BRIDGE_POOL` | shared SHM pool file |
| `WWN_ROOTLESS_PROBE` | freshness file (`frame_seq`, backend) |
| `WAWONA_SHM_CAPTURE` | directory for first-frame PPM captures |
| `WWN_WAYLAND_DISPLAY` | Wayland display socket |
| `WWN_WAYLAND_SHM` | shared wl_shm pool file |
