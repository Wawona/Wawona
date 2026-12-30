# W256-010 session ownership

Host: Windows Server 2022.
Base commit: `f7cf569b9401ff6244d5e385b898cbc80672764c`.
Binaries: `C:\tmp\wawona-w256-003\debug`.
Fixture root: `C:\tmp\w256-010`.

Start now allocates a private child directory under `--runtime`. Parent files are left alone. This note is the safety checkpoint. Native app launch is recorded in `docs/windows-host/w256-010-launch.md`.

## Commands

```text
$env:CARGO_TARGET_DIR = "C:\tmp\wawona-w256-003"
cargo build -p wawona-windows-host --bins
cargo test -p wawona-windows-host --bins
powershell -NoProfile -ExecutionPolicy Bypass -File C:\tmp\w256-010\run-safety.ps1
$env:WAWONA_GATE_ARTIFACTS = "C:\tmp\w256-010\gate"
C:\tmp\wawona-w256-003\debug\wawona-windows-gate.exe
```

## Results

| Case | Result |
| --- | --- |
| Parent sentinels `sent.stop`, `sent.ready`, `sent.host.log`, `sent.owner.lock`, `sent.session.tmp`, `wayland-0`, `wayland-0.lock`, `stop`, `ready`, `host.log` | Start exit 0, pid 7592. Sentinel contents unchanged after start and stop. Stop exit 0. |
| `--display ..\escape` | Exit 1. Parent runtime stayed empty. |
| Foreign non-listening socket in the parent | Start exit 0. Socket stayed after start and stop. |
| Concurrent starts, different store paths | Both running, pid 7032 and pid 9184. Stop of store A left store B running. |
| Record path is a directory, sleeper ignores stop | Start exit 1. `session record path is a directory`. No new sleeper. Parent `fail.stop` stayed `keep-stop`. Record directory stayed. No session child remained. |
| Live session, then failed start of another id | Live pid 3356 stayed running. Failed start exit 1. Live stop exit 0. |
| Junction parent | Exit 1. `reparse path is not allowed`. Target `keep.txt` stayed. |

`wawona-windows-gate` printed `wawona-windows-gate: pass` and exited 0.

## Still open

Native local app launch is the next checkpoint. IME, drag-and-drop, and GL/Vulkan GPU sharing are not started. The GUI is not wired to this command. Ports remains a local overlay. Full CI failures other than the Windows host gate remain open and were not weakened.
