# wawona-windows-host

Native Windows present for host Wayland. Guests commit SHM through the same
`wawona-bridge` control socket and shared pool the macOS rootless presenter
uses. Each surface becomes a DWM `WS_OVERLAPPEDWINDOW`.

- GPU: D3D11 hardware, then WARP. The host uploads BGRA SHM and draws a
  textured quad into a flip swap chain.
- CPU: GDI `StretchDIBits` of the same BGRA SHM.

The Smithay compositor crate does not compile on Windows yet. `wayland-sys`
and `wayland-backend` still use `std::os::unix`. This host is the Windows
present path until that backend can open an AF_UNIX display.

Wired on this display: `wl_compositor`, `wl_shm` v2, `wl_output`, `wl_seat`,
`wl_data_device_manager`, `xdg_wm_base` with ping, `xdg_toplevel`, `xdg_popup`,
`wl_subcompositor`, `zxdg_decoration_manager_v1`, `xdg_activation_v1`,
`zxdg_output_manager_v1`, `wp_viewporter`, `wp_fractional_scale_manager_v1`,
`wp_cursor_shape_manager_v1`, and `zwp_text_input_manager_v3`.

Not wired yet, because the Smithay core is not on Windows: `wl_fixes`,
`wl_shell`, `zwp_linux_dmabuf_v1`, layer shell, screencopy, clipboard MIME
transfer, and the rest of the desktop catalog in `docs/protocol-status.md`.
Linux dmabuf is not the Windows present path. SHM is uploaded to D3D11 or
copied with GDI. The data device currently reports an empty selection. Text
input accepts enable and commit, and does not yet drive a Windows IME.

```powershell
cargo build -p wawona-windows-host --release
.\target\release\wawona-windows-host.exe --demo
```

`--demo` is an in-process guest. It opens two toplevels: surface 1 on D3D11
and surface 2 on GDI SHM. Without `--demo`, the host waits for a guest on
`%LOCALAPPDATA%\Wawona\wawona-bridge.sock`.

The host also opens a Wayland display at `%LOCALAPPDATA%\Wawona\wayland-0`.
`wawona-wayland-client` connects there, creates an xdg toplevel, and commits
wl_shm frames. The host advertises `wl_shm` formats at bind, plus `wl_seat`,
`wl_output`, server-side decorations, activation, clipboard selection, xdg
output, viewporter, fractional scale, cursor shape, and text input. It
forwards pointer motion, buttons, keys, and modifiers from the DWM window.
Resizing the window sends a new xdg configure, and the lab client commits a
buffer of that size. Destroyed objects get `wl_display.delete_id`. The host
keeps listening after the last client window closes. Windows AF_UNIX cannot
pass the pool file descriptor or the keymap fd, so both sides use the file in
`WWN_WAYLAND_SHM` (default `wayland.shm` beside the socket) and the lab
client reads the raw key code.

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
