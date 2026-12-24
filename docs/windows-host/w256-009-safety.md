# W256-009 session and clipboard safety

Host: Windows Server 2022, `\\.\DISPLAY2` 1024x768, scale 1.00.
Base commit: `00d8848805fb837cf32dabf6e9f033ebf39fc986`.
Verified tree: `d2238e22ebe0213cc67dbe3a19224dcce2b67bac`.
Binaries: `C:\tmp\wawona-w256-003\debug`.
Fixture root: `C:\tmp\w256-009b`.

This pass does not repeat the GTK Unicode clipboard proof from `00d88488`. It checks the remaining session and clipboard safety rules, then retests sequential CSD drags and the Windows gate.

## Commands

```text
$env:CARGO_TARGET_DIR = "C:\tmp\wawona-w256-003"
cargo build -p wawona-windows-host --bins
cargo test -p wawona-windows-host --bins
powershell -NoProfile -ExecutionPolicy Bypass -File C:\tmp\w256-009\run-session.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File C:\tmp\w256-009b\clip-fixture.ps1
$env:WAWONA_GATE_ARTIFACTS = "C:\tmp\w256-009b\gate"
C:\tmp\wawona-w256-003\debug\wawona-windows-gate.exe
```

The CSD drag rerun held the left button for 400 ms before moving, and clicked 20 px inside each edge so the layered shadow did not swallow the press.

## Session results

| Case | Result |
| --- | --- |
| `--display ..\escape` | Exit 1. `display must be a single path basename`. Runtime unchanged. |
| `--display C:\tmp\w256-009\escape` | Exit 1. Same error. Escape path was not created. |
| Case alias `AliasRuntime` then `aliasruntime` | First start running, pid 1040. Second start refused: runtime already owned. Socket stayed. |
| Junction `runtime-junction` to that runtime | Exit 1. `reparse path is not allowed`. Target socket stayed. |
| Unrelated live host socket | Exit 1. `wayland socket already exists`. Foreign host pid 9056 stayed alive and the socket stayed. |
| Two concurrent starts, one runtime | `conc-a` running, pid 8788. `conc-b` refused: runtime already owned. |
| Corrupt record `{not-json` | Exit 1. Record stayed. |
| Record path is a directory | Exit 1. `Access is denied`. No new host remained. Socket was not created. Record directory stayed. |
| Forged pid 700, creation 1 | Exit 1. Identity mismatch. Pid 700 stayed alive. Owned host stayed alive. |
| Clean stop | Exit 0. Unrelated `unrelated.txt` stayed. Socket was removed. |
| Sleeper host that ignores stop | Start exit 5, state `starting`. Stop exit 6. Sleeper stayed alive until the fixture process was ended. |
| Focus of a maximized window | Focus exit 0, focused true, zoomed true before and after. |

Unrelated `gtk4-demo` pid 3608 and host pid 700 were alive after the fixtures.

## Clipboard results

Comparisons printed only match booleans. Fixture strings were not written to the host log.

| Case | Result |
| --- | --- |
| GTK Copy while the client was focused | Windows clipboard matched the client fixture. |
| External fixture written while unfocused, then the client focused again | Windows clipboard still matched the external fixture. |
| Clipboard held during Copy, then a newer external fixture | Windows clipboard matched the newer external fixture. |
| External custom format only | Windows clipboard had no text. GTK paste area stayed empty. |

The basic Unicode GTK proof was not rerun.

## CSD drags and gate

One CSD client, start `40,30 512x352`:

```text
right 512x352 -> 536x352, origin stayed
bottom 536x352 -> 536x376, origin stayed
left 536x376 -> 560x376, left edge moved
top 560x376 -> 560x400, top edge moved
bottom-right 576x416
bottom-left 592x432, left edge moved
top-right 608x448, top edge moved
top-left 624x458, left and top moved
right shrink 624x458 -> 604x458
bottom shrink 604x458 -> 604x438
```

Client resize requests: Right, Bottom, Left, Top, BottomRight, BottomLeft, TopRight, TopLeft, Right, Bottom.

`wawona-windows-gate` exited 0. `cargo test -p wawona-windows-host --bins` exited 0. The machine-session display test and the clipboard bound test passed.

## Still open

Native local app launch, IME, drag-and-drop, and GL/Vulkan GPU sharing were not started. The GUI is not wired to this command. Ports remains a local overlay. Induced `SetClipboardData` failure was not run. Full CI failures other than the Windows host gate remain open and were not weakened.
