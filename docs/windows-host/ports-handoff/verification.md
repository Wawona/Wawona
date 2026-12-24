# Verification record

Recorded on Windows Server 2022. This is a local rebuild of the handoff patches. It is not a Ports rebuild.

## Pins

| Item | Value |
|---|---|
| Ports development | `946e67d7f5cc8ea9708951b3b9243fcab14f7eaf` |
| Darwin Wayland | `1.24.0`, SHA-256 `82892487a01ad67b334eca83b54317a7c86a03a89cfadacfef5211f11a5d0536` |
| Darwin GTK | git `98775b29819c967307feb346c32369ee69d0783b` |
| Windows GTK tarball | `gtk-4.24.2.tar.xz`, SHA-256 `05561abc25d1b1400136bf79ab68830cb4b053d1922ae97e551b3f19755bf3cb` |
| wayland-protocols | `1.48`, SHA-256 `398036ac0eb6484982ddbde7ff86848d753231f9cdeeae983f06b52946625aa1` |
| Local xkbcommon used by this GTK build | `1.7.0`, tarball SHA-256 `20d5e40dabd927f7a7f4342bebb1e8c7a59241283c978b800ae3bf60394eabc4` |
| Ports xkbcommon pin | `1.8.1`, SHA-256 `c65c668810db305c4454ba26a10b6d84a96b5469719fe3c729e1c6542b8d0d87` |
| Wayland patch SHA-256 | `8d4005af1c7e8fbebf04e1001d7bd52e0c210895ef712591f4c6a76cedf484d7` |
| GTK patch SHA-256 | `5dbc1da1dd06c350715adcf1c0683dadff2411f0c05d70dc7553292c99477518` |

The local GTK build used xkbcommon 1.7.0. That is not the Ports 1.8.1 pin. A Ports rebuild still has to prove 1.8.1.

## Toolchain

- gcc 16.2.0, MSYS2 UCRT64
- meson 1.13.0
- ninja 1.13.2
- Python 3.14.11
- pkg-config 3.0.11
- glib 2.90.3, cairo 1.18.6, pango 1.59.0, graphene 1.10.8
- libffi 3.8.3, from the Wayland meson configure

## Commands

Fresh Wayland 1.24.0 extract, `git apply --check -p1` of `wayland-1.24.0-windows-client-transport.patch`: exit 0. `git apply -p1`: exit 0.

Fresh GTK 4.24.2 extract, `git apply --check -p1` of `gtk-4.24.2-windows-wayland.patch`: exit 0. `git apply -p1`: exit 0. The applied tree keeps `NULL` literals. The patch does not contain `/dev//dev/nulll`.

```
meson setup C:\tmp\wayland-1.24.0-win-build C:\tmp\wayland-1.24.0-win --prefix=C:\tmp\wayland-1.24.0-win-prefix -Dtests=false -Ddocumentation=false -Ddtd_validation=false
ninja -C C:\tmp\wayland-1.24.0-win-build
ninja -C C:\tmp\wayland-1.24.0-win-build install
```

Setup exit 0. Ninja exit 0. Install exit 0. `wayland-client.pc` reports version 1.24.0.

```
cc ... win-handle-test.c libwayland-private.a -lws2_32
C:\tmp\win-handle-test.exe
```

Compile exit 0. Test exit 0. The test rejected negative fds, rejected handles `0x80000000` and `0x100000001`, accepted `0x7fffffff`, and checked close and dup error paths.

C client against the Rust host, isolated runtime `C:\tmp\wwn-handoff-rt`, display `wayland-handoff`:

```
libwayland-shm-client.exe
```

Exit 0. Output: `libwayland-shm-client: configured=1 frames=200`. The host titled the window `Wawona: libwayland client (d3d11-hardware)` and presented 640x480 SHM. The host binary was `C:\tmp\wawona-prod-rebuild\debug\wawona-windows-host.exe`. The client library was the 1.24.0 Windows build.

GTK configure and build from the applied 4.24.2 tree, against wayland-client 1.24.0:

```
meson setup C:\tmp\gtk-wl-build-124b C:\tmp\gtk-apply-check ... -Dwayland-backend=true -Dwin32-backend=true
ninja -C C:\tmp\gtk-wl-build-124b
```

Setup exit 0. Ninja exit 0. Meson reported display backends `wayland` and `win32`. The Wayland compile printed a winsock include-order warning. It did not fail the build.

`gtk4-demo.exe` with `GDK_BACKEND=wayland`, `GSK_RENDERER=cairo`, `XKB_CONFIG_ROOT=C:\agent\repos\Wawona\third_party\xkb`, runtime `C:\tmp\wwn-gtk-124-rt`, display `wayland-gtk124`: the process stayed up. The host window title was `Wawona: GTK Demo (d3d11-hardware)`. The host presented an 828x629 SHM buffer. Without `XKB_CONFIG_ROOT`, the same demo exited after `xkbcommon: ERROR: failed to add default include path`.

Binary hashes from this rebuild:

- `libwayland-client-0.dll` `810f38214560dc4158532d3e84d6157b03c66fd9d9c5aaad03b2b5c72da22e94`
- `libgtk-4-1.dll` `9354f1375ffbfa969a32b6b966a0491a27082729347ea6f22430c4f11a8c5d8d`
- `gtk4-demo.exe` `41ce866f70e6a974776456558f292a9583766916b4850d3c233dd1730fb98693`

## Not proven

- Ports itself was not rebuilt. The Ports push remains denied for this environment.
- Popup, IME, clipboard, drop, and DPI were not exercised on this 1.24.0 rebuild.
- `cargo xtask --help` exited 101 with 71 errors. The first error is `std::os::unix::fs::PermissionsExt` in `xtask/src/artifact/mod.rs`.
- GPU buffer import was not run. The mapped windows were D3D11 uploads of SHM. WARP was not used as hardware proof.
- `GDesktopAppInfo` lookup is not implemented.
