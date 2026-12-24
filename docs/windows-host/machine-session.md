# Windows machine session

This is the compositor-side boundary for Start, Focus, and Stop. It launches a real `wawona-windows-host` process. It does not report a machine as running until that process is alive and the Wayland socket exists.

The Exact GUI branch is not edited here. A GUI can call the command below and read one JSON object from stdout.

## Command

```text
wawona-machine-session start --id ID --decoration default|csd|ssd --runtime DIR [--host PATH] [--display wayland-0] [--kind wayland]
wawona-machine-session status --id ID
wawona-machine-session focus --id ID
wawona-machine-session stop --id ID
```

`WWN_MACHINE_STORE` selects the directory that holds `<id>.session`. The default is `%TEMP%\wawona-machine-sessions`.

Machine ids are 1 to 64 characters: letters, digits, dot, underscore, or hyphen.

## Decoration mapping

| GUI value | Host policy |
| --- | --- |
| `default` | `WWN_DECORATION_POLICY=auto` |
| `csd` | `WWN_DECORATION_POLICY=csd` |
| `ssd` | `WWN_DECORATION_POLICY=force-ssd` |

`ssd` forces server decorations. `csd` prefers client decorations and still lets the client negotiate. `default` leaves the host auto policy.

## States

- `running`: the recorded pid is alive and `DIR\wayland-0` exists.
- `starting`: the pid is alive but the socket is not ready. Start returns this only after the wait expires, with exit code 5.
- `exited`: the record exists but the pid is gone.
- `stopped`: no record, or stop completed and removed the record.
- `unsupported`: `--kind` is not `wayland`. SSH is not implemented.

Start does not write `running` before the socket exists. Status rechecks the pid and the socket, so a dead host is not left marked running.

## Stop

Stop writes the host stop file named by `WWN_MACHINE_STOP`. The host asks its UI thread to quit. If the process is still alive after that, the host exits. Stop returns success only after the recorded pid is gone. It does not stop any other `wawona-windows-host` process.

## Exit codes

| Code | Meaning |
| --- | --- |
| 0 | The command completed |
| 1 | Invalid argument or launch error |
| 3 | Unsupported machine kind |
| 4 | Start found the machine already running, or focus found no window or could not focus it |
| 5 | The host exited or the socket did not appear |
| 6 | Stop timed out and the pid is still alive |

## Proof on this VM

Windows Server 2022. Host and CLI built in `C:\tmp\wawona-w256-003`.

```text
wawona-machine-session start --id local-csd --kind ssh ...
{"ok":false,"id":"local-csd","state":"unsupported","kind":"ssh"}
exit 3

wawona-machine-session start --id local-csd --decoration csd --runtime C:\tmp\w256-005-machine --host C:\tmp\wawona-w256-003\debug\wawona-windows-host.exe
{"ok":true,"id":"local-csd","state":"running","pid":8548,"decoration":"csd",...}
exit 0

decoration client committed geometry 480x320 buffer 512x352

wawona-machine-session focus --id local-csd
{"ok":true,"id":"local-csd","state":"running","pid":8748,"hwnd":4719084,"foreground":4719084,"focused":true}
exit 0

wawona-machine-session stop --id local-csd
{"ok":true,...,"state":"stopped","pid":8548}
exit 0

wawona-machine-session status --id local-csd
{"ok":true,"id":"local-csd","state":"stopped"}
exit 0

wawona-machine-session start --id local-ssd --decoration ssd ...
host log: decoration policy force-ssd
client committed geometry server 480x320
stop exit 0
```

`SetForegroundWindow` alone left the previous foreground window in place. Focus attaches to that window thread, then checks `GetForegroundWindow`.
