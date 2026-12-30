# W256-011 local application identity

Host: Windows Server 2022, `\\.\DISPLAY2` 1024x768, scale 1.00.
Base commit: `08e63b876ac4c90f6b51ec02a72ed332a48cb1ee`.
GTK 4.24.2 Wayland build: `C:\tmp\gtk-wl-build-124b\demos\gtk-demo\gtk4-demo.exe`.
Binaries: `C:\tmp\wawona-w256-003\debug`.

Application `running` now requires the launched process identity and a mapped toplevel from the Wayland client whose OS peer pid matches that process or a verified descendant. A visible `Wawona:` title is not used. Host state stays separate.

## Commands

```text
$env:CARGO_TARGET_DIR = "C:\tmp\wawona-w256-003"
cargo build -p wawona-windows-host --bins
powershell -NoProfile -ExecutionPolicy Bypass -File C:\tmp\w256-011\run-identity.ps1
```

## Results

| Case | Result |
| --- | --- |
| Start `id-a` | Exit 0. Host pid 8592 running. `app` was `none`. |
| Unrelated decoration client | Mapped while `app` stayed `none`. |
| Launch sleeper that never connects | Launch exit 5. Status `app` `starting`, pid 6344. No `app_hwnd`. The unrelated window did not make the sleeper `running`. |
| Sleeper exit | Status `app` `exited`. Host stayed running. |
| Launch GTK while the unrelated client stayed mapped | Exit 0. App pid 4280, client id 10, peer pid 4280, window id 2, HWND 7864952. |
| Focus | Exit 0. Focused HWND 7864952 matched the launched client. |
| GTK exit | Status host running, app exited. |
| GTK relaunch | Exit 0. App pid 7232, client id 16, HWND 86246288. |
| Corrupt `app.json` | Status exit 1. `application record is corrupt`. |
| Stop | Exit 0. Relaunched GTK exited. Foreign sleeper pid 8820 stayed running. |

The adapter contract is `docs/windows-host/machine-session-adapter.md`. The Exact GUI branch was not edited.
