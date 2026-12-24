# W256 Windows GPU buffer import

Windows Server 2022. Source commit for the capability check is `103f1668`. The dmabuf probe was added after that commit. Binaries were built in `C:\tmp\wawona-w256-018`.

This VM does not have a hardware GPU path for OpenGL or EGL external buffers. The Windows host still presents `wl_shm` buffers. That upload is not GPU buffer import. `D3D11CreateDevice` with the hardware driver type succeeds here, and the adapter behind that device is `Microsoft Basic Render Driver`. WARP reports the same adapter. Neither result is hardware OpenGL or EGL.

## Detection

```text
cargo run --manifest-path C:\tmp\w256-gpu-probe\Cargo.toml --target-dir C:\tmp\w256-gpu-probe\target
```

Exit 0.

```text
dxgi adapter=0 name=Microsoft Basic Render Driver vendor=0x1414 device=0x008c dedicated=0 flags=0x2 software=true
dxgi adapter=1 name=Microsoft Basic Render Driver vendor=0x1414 device=0x008c dedicated=0 flags=0x0 software=false
dxgi adapter=2 name=Microsoft Basic Render Driver vendor=0x1414 device=0x008c dedicated=0 flags=0x0 software=false
d3d11 hardware ok adapter=Microsoft Basic Render Driver vendor=0x1414 device=0x008c feature=0xb000
d3d11 warp ok adapter=Microsoft Basic Render Driver vendor=0x1414 device=0x008c feature=0xb000
opengl vendor=Microsoft Corporation
opengl renderer=GDI Generic
opengl version=1.1.0
opengl proc=wglDXOpenDeviceNV present=false
egl library=libEGL.dll loaded=0
```

The display device in use is `Virtual Display Driver`. `Red Hat VirtIO GPU DOD controller` is installed as a display-only driver (`viogpudo.sys`). DXGI does not enumerate a VirtIO 3D adapter. No system `libEGL.dll` is present. Edge has a private `libEGL.dll`, and that copy was not loaded.

The host records the same result at startup:

```text
gpu capability import=0 adapter=Microsoft Basic Render Driver vendor=0x1414 device=0x008c adapter_software=1 d3d_hardware_driver=1 gl_vendor=Microsoft Corporation gl_renderer=GDI Generic gl_version=1.1.0 egl=0 wgl_dx_interop=0 reason=adapter-is-software,opengl-is-software,libEGL-missing,wgl-dx-interop-missing
```

`Microsoft Basic Render Driver` is treated as software even when the DXGI software flag is clear. `GDI Generic` 1.1 is treated as software OpenGL. External import stays closed unless the adapter is not software, OpenGL is not software, `libEGL.dll` loads from the process search path, and the WGL DX interop entry points exist.

## Negotiation

Before this change, a Windows bind of `zwp_linux_dmabuf_v1` advertised the IOSurface modifier for ARGB8888 and XRGB8888. Windows cannot import that buffer. The host now binds the global and sends no format or modifier.

```text
wawona-dmabuf-probe.exe
```

Exit 0.

```text
bind zwp_linux_dmabuf_v1 version=4
formats=0 modifiers=0
```

The probe binds version 3, which is the version that would carry `modifier` events. No external-buffer client was run, because this machine has no hardware OpenGL or EGL import path. No fence or frame-callback sync path was added for a buffer type this host cannot import.

`wl_shm` presentation is the fallback. The host window title can still say `d3d11-hardware` when `D3D11CreateDevice` accepts the hardware driver type. On this VM that title means the D3D11 driver type, and the adapter is the Microsoft Basic Render Driver. It does not mean a client GPU buffer was imported.

## Commands

```text
cargo build -p wawona-windows-host --bins --target-dir C:\tmp\wawona-w256-018
cargo test -p wawona-windows-host --bin wawona-windows-host --target-dir C:\tmp\wawona-w256-018 -- --test-threads=1
cargo check -p wawona --target-dir C:\tmp\wawona-w256-018
$env:WAWONA_GATE_ARTIFACTS = "C:\tmp\w256-gpu-gate"
C:\tmp\wawona-w256-018\debug\wawona-windows-gate.exe
```

`cargo build` exited 0. The host tests exited 0 with 29 tests, including `basic_render_is_software_even_without_the_dxgi_flag`, `gdi_generic_is_software_opengl`, `import_stays_closed_without_egl_or_hardware_gl`, and `live_probe_does_not_call_software_rendering_an_import_path`. `cargo check -p wawona` exited 0 on this Windows VM. A Linux or macOS build was not run here.

`wawona-windows-gate` exited 0 and printed `wawona-windows-gate: pass`. The gate host log contains the capability line above.

CSD decoration client exited 0 with `done frames=8 mode=client` and buffer `512x352`. SSD decoration client exited 0 with `done frames=8 mode=server` and buffer `480x320`.

## Limits

Hardware OpenGL or EGL buffer import, resize of an external buffer, repeated external frames, close, and device loss were not run. There is no hardware adapter, no hardware OpenGL renderer, and no EGL runtime to import from.

`wl_drm`, `wl_eglstream_display`, `zwlr_export_dmabuf_manager_v1`, and `zwp_linux_explicit_synchronization_v1` are still advertised. Export dmabuf cancels when the host has no export capability. Those globals were not used as a GPU import path in this round.

Vulkan import was not started. Wayland-to-Windows drag was not started.
