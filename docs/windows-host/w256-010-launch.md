# W256-010 local application launch

Host: Windows Server 2022, `\\.\DISPLAY2` 1024x768, scale 1.00.
Safety commit: `445959196edea9a737c7a04550b6a37189322666`.
Launch commit: `ed95a68f767e2335a463e0e278a4c59262f30c0e`.
GTK 4.24.2 Wayland build: `C:\tmp\gtk-wl-build-124b\demos\gtk-demo\gtk4-demo.exe`.
GTK SHA-256: `41ce866f70e6a974776456558f292a9583766916b4850d3c233dd1730fb98693`.
Binaries: `C:\tmp\wawona-w256-003\debug`.

Launch uses an explicit executable and argument vector. It does not use a shell. Host state and application state are reported separately.

## Commands

```text
$env:CARGO_TARGET_DIR = "C:\tmp\wawona-w256-003"
cargo build -p wawona-windows-host --bins
$env:GDK_BACKEND = "wayland"
$env:GSK_RENDERER = "cairo"
$env:XKB_CONFIG_ROOT = "C:\agent\repos\Wawona\third_party\xkb"
powershell -NoProfile -ExecutionPolicy Bypass -File C:\tmp\w256-010\run-app.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File C:\tmp\w256-010\run-safety.ps1
$env:WAWONA_GATE_ARTIFACTS = "C:\tmp\w256-010\gate2"
C:\tmp\wawona-w256-003\debug\wawona-windows-gate.exe
```

## Results

| Case | Result |
| --- | --- |
| Start `app-a` | Exit 0. Host pid 8548 running. `app` was `none`. |
| Launch missing executable | Exit 1. Host stayed running. `app` stayed `none`. |
| Launch pinned `gtk4-demo` | Exit 0. App pid 1660, creation `134425710642268300`. `host` running and `app` running. |
| Focus | Exit 0. Focused true. Foreground HWND matched the host window. |
| Screenshot | `docs/windows-host/windows-gtk4-session-launch.png`, 828x629. The GTK Demo list and Info page are visible. |
| Second session `app-b` | Start exit 0, host pid 684. Launch exit 0, app pid 8592. |
| Client exit on `app-a` | Status exit 0. Host running, app exited. Host pid 8548 stayed alive. Session B stayed running. |
| Host exit on `app-b` | Status exit 5. Host exited, app exited. |
| Stop | `app-a` stop exit 0. `app-b` stop exit 0 after the host had already exited. |

The safety fixtures were rerun after the launch change. Parent sentinels, the foreign non-listening socket, concurrent store paths, failed persistence, the live session, and the junction case matched the safety checkpoint. `wawona-windows-gate` printed `wawona-windows-gate: pass` and exited 0.

## Still open

IME, drag-and-drop, and GL/Vulkan GPU sharing are not started. The GUI is not wired to this command. SSH is not implemented. Ports remains a local overlay. Full CI failures other than the Windows host gate remain open and were not weakened.
