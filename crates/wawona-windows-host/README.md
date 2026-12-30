# wawona-windows-host

Native Windows present for the Smithay compositor. The Wawona core opens the
Wayland display. Each toplevel becomes a DWM `WS_OVERLAPPEDWINDOW`.

- GPU: D3D11 hardware, then WARP. The host uploads BGRA SHM and draws a
  textured quad into a flip swap chain.
- CPU: GDI `StretchDIBits` of the same BGRA SHM.

Smithay, `wayland-sys`, and `wayland-backend` run on this host through
`wawona-portable-io`. Windows AF_UNIX has no `SCM_RIGHTS`, so the patched
Wayland backend frames each file descriptor and the peer duplicates the
handle. The lab client is a real `wayland-client` that passes its SHM pool
that way.

`--demo` still paints the bridge windows without a Wayland client. The Smithay
path is the product path. The hand-rolled `wayland.rs` host is not started.

Windows support stays experimental until the host gate, real-client matrix,
clipboard, IME, multi-monitor DPI, and soak all pass. Current limits: SHM
present only, no GPU buffer import, no IME, experimental Windows-to-Wayland
OLE text and file URI drops, no Wayland-to-Windows drag, and no signed
installer.

The fail-closed gate is `wawona-windows-gate`. It starts the Smithay host and
the lab client, then checks the window title, advancing frames, a subsurface
composited into that window, resize, pointer and key delivery, close of only
that client, and a second client. It writes the host log, client log, and a
captured frame. A screenshot alone is not a pass.

```powershell
cargo build -p wawona-windows-host --bins
.\target\debug\wawona-windows-gate.exe
```

```powershell
cargo build -p wawona-windows-host --release
.\target\release\wawona-windows-host.exe --demo
```

Without `--demo`, the host starts the Smithay core and listens on
`%LOCALAPPDATA%\Wawona\smithay\wayland-0` unless `WWN_SMITHAY_RUNTIME` or
`WAYLAND_DISPLAY` is set. The host presents the composited scene for each
window, including subsurfaces, and places xdg popups as owned windows.
`wawona-wayland-client` connects there, creates an xdg toplevel, attaches a
subsurface, and commits wl_shm frames.

```powershell
.\target\release\wawona-windows-host.exe
.\target\release\wawona-wayland-client.exe
```

| Flag / env | Role |
|---|---|
| `--present auto\|gpu\|cpu` | Present backend. Smithay windows use D3D11 when it is available |
| `WWN_SMITHAY_RUNTIME` | Directory for the Smithay Wayland socket |
| `WAYLAND_DISPLAY` | Socket name, default `wayland-0` |
| `WAWONA_XKB_DATAROOT` | xkeyboard-config root. The host also looks beside the exe and in `third_party/xkb` |
| `WWN_BRIDGE_CONTROL` | AF_UNIX control socket for `--demo` |
| `WWN_BRIDGE_POOL` | shared SHM pool file for `--demo` |
| `WWN_ROOTLESS_PROBE` | freshness file (`frame_seq`, backend) |
| `WAWONA_SHM_CAPTURE` | directory for first-frame PPM captures |
