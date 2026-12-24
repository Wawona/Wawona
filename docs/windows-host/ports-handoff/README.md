# Windows Ports handoff

This directory is the source-only handoff for a Windows target variant.
It does not change the Darwin Ports pins.

Ports `development` at `946e67d7f5cc8ea9708951b3b9243fcab14f7eaf` still pins:

- Wayland `1.24.0`, tarball SHA-256 `82892487a01ad67b334eca83b54317a7c86a03a89cfadacfef5211f11a5d0536`, Darwin patches in `patches/wayland`
- GTK git `98775b29819c967307feb346c32369ee69d0783b`, Darwin patches in `patches/gtk`

Those Darwin sources and patches stay as they are. The Windows variant is separate:

- Wayland stays `1.24.0` with the same tarball hash. Apply `wayland-1.24.0-windows-client-transport.patch` only for the Windows target.
- GTK for Windows is the `4.24.2` tarball, SHA-256 `05561abc25d1b1400136bf79ab68830cb4b053d1922ae97e551b3f19755bf3cb`. Apply `gtk-4.24.2-windows-wayland.patch` only for that Windows target. Do not apply it to the Darwin GTK pin, and do not lower the GTK Wayland requirement. The Windows GTK patch keeps `wayland_req` at `>= 1.24.0`.

Ben can apply these files with his own Ports access. This environment cannot push `Wawona/Ports`.

## Files

| File | Ports target |
|---|---|
| `wayland-1.24.0-windows-client-transport.patch` | apply at the root of the extracted `wayland-1.24.0` tree, Windows target only |
| `gtk-4.24.2-windows-wayland.patch` | apply at the root of the extracted `gtk-4.24.2` tree, Windows target only |
| `sources-windows.toml` | new manifest entries, not replacements of the Darwin entries |
| `wayland-windows.sh` | Windows recipe |
| `gtk-windows.sh` | Windows recipe |
| `win-handle-test.c` | handle-width test built against the patched Wayland sources |
| `verification.md` | commands, exit codes, and what is still unproven |

## Apply

From a fresh extract of each pinned tarball:

```sh
patch -p1 < wayland-1.24.0-windows-client-transport.patch
patch -p1 < gtk-4.24.2-windows-wayland.patch
```

`git apply --check -p1` succeeded on fresh extracts of both tarballs in this run.

## Transport compatibility

Windows AF_UNIX has no `SCM_RIGHTS`. The C client and the Rust Smithay host use the same frame:

- magic `0x324E4157`
- payload length, little-endian `u32`
- fd count, little-endian `u32`
- sender pid, little-endian `u32`
- frame sequence, little-endian `u32`
- payload bytes
- one little-endian `u64` handle per fd

The receiver reads the peer pid with `SIO_AF_UNIX_GETPEERPID` and duplicates each handle with `DuplicateHandle` from that process. It never adopts the raw handle value. The peer pid is recorded for the connection and a later change is rejected. A data payload must be non-empty. After every named handle is duplicated, the receiver queues an acknowledgement with payload length 0, fd count 0, and the same sequence. Data frames and acknowledgements share one ordered transmit queue, so an acknowledgement is never written into a partially sent frame. The sender keeps its duplicate open until that acknowledgement. An unknown or duplicate acknowledgement fails the connection. A missing acknowledgement shuts the socket down before the unacknowledged duplicates are released, and later sends or receives fail.

A Wayland fd in the C ABI stays a signed 32-bit `int`. Creation rejects a `HANDLE` or `SOCKET` above `0x7fffffff` instead of truncating it. `wl_win_raw_fd` rejects a negative fd and widens a non-negative fd. The wire handle remains a `u64`. The Rust side stores the local descriptor as `RawFd = isize` in `wawona-portable-io` and also sends the duplicated handle as `u64`.

## Capability boundary

`g_desktop_app_info_get_string` returns `NULL` because desktop application lookup is not implemented. That `NULL` means no desktop application info. It is not an implementation of `GDesktopAppInfo`.

This Windows Wayland build does not provide the Wayland server library, cursor themes, Linux dmabuf, DRM, or GBM.

## What this handoff does not claim

A local lab build is not a Ports rebuild. GPU upload of SHM is not GPU buffer import. WARP is not hardware. The earlier GTK proof used a local Wayland `1.23.1` tree whose protocol XML had been moved forward. This handoff uses unmodified Wayland `1.24.0` protocol XML.
