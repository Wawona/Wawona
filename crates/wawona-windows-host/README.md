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

| Flag / env | Role |
|---|---|
| `--present auto\|gpu\|cpu` | `auto` uses GPU for surface 1 and CPU SHM for surface 2 |
| `WWN_BRIDGE_CONTROL` | AF_UNIX control socket |
| `WWN_BRIDGE_POOL` | shared SHM pool file |
| `WWN_ROOTLESS_PROBE` | freshness file (`frame_seq`, backend) |
| `WAWONA_SHM_CAPTURE` | directory for first-frame PPM captures |
