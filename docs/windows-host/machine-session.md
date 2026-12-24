# Windows machine session

This is the compositor-side boundary for Start, Focus, and Stop. It launches a real `wawona-windows-host` process. It reports `running` only after that process is the recorded process and the Wayland socket accepts a connection.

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

## Typed record

Each session file is one JSON object:

| Field | Type | Meaning |
| --- | --- | --- |
| `id` | string | Machine id |
| `pid` | number | Host process id |
| `created` | number | Process creation `FILETIME`, 100 ns units |
| `decoration` | string | `default`, `csd`, or `ssd` |
| `runtime` | string | Canonical runtime directory |
| `display` | string | Wayland display basename |
| `stop` | string | Stop file, `runtime/id.stop` |
| `ready` | string | Readiness file, `runtime/id.ready` |
| `nonce` | string | Start nonce echoed by the host |
| `lock` | string | Session lock file, `runtime/id.owner.lock` |

`--display` must be one basename: letters, digits, dot, underscore, or hyphen. A path, `..`, or an absolute name is rejected before any runtime file is touched.

The runtime path is canonicalized. A junction or directory symlink is rejected. Two names that resolve to the same directory are the same runtime.

The store lock is `store.lock`. The CLI opens it with no sharing and keeps that handle until the command ends. The lock file is not deleted, and a stale pid is not used to remove it. The host holds `runtime/id.owner.lock` the same way for the life of the process.

Start refuses an existing Wayland socket or `display.lock`. It does not delete them. A machine-session host also refuses to bind over an existing socket or lock.

Records are written to a temp file and replaced with `MoveFileExW`.

A live process is the same session only when `OpenProcess`, `GetExitCodeProcess`, and `GetProcessTimes` match both the recorded pid and the recorded creation time. `tasklist` is not used.

## Decoration mapping

| GUI value | Host policy |
| --- | --- |
| `default` | `WWN_DECORATION_POLICY=auto` |
| `csd` | `WWN_DECORATION_POLICY=csd` |
| `ssd` | `WWN_DECORATION_POLICY=force-ssd` |

`ssd` forces server decorations. `csd` prefers client decorations and still lets the client negotiate. `default` leaves the host auto policy.

## States

- `running`: the recorded pid is alive, the creation time matches, `runtime/id.ready` names that pid, creation time, and nonce, and an AF_UNIX connect succeeds.
- `starting`: the owned process is alive but the socket is not ready. Start returns this only after the wait expires, with exit code 5.
- `exited`: the record exists but the owned process is gone.
- `stopped`: no record, or stop completed and removed the record.
- `unsupported`: `--kind` is not `wayland`. SSH is not implemented.

A runtime directory can belong to only one live session. Start refuses a second session on the same runtime.

The host is launched with the CLI standard handles marked non-inheritable, so a caller that captures stdout does not wait on the host.

## Stop

Stop writes `runtime/id.stop` only when the record path matches that file and the live process creation time matches the record. The host asks its UI thread to quit. Stop returns success only after that owned process is gone. If the pid is alive but the creation time does not match, stop returns an error and leaves the process and the record alone. Stop does not kill the process when the wait expires. It returns exit code 6.

## Focus

Focus requires a running owned session. It prefers a visible window whose title starts with `Wawona`, attaches to that window thread, and checks `GetForegroundWindow`. A minimized window is restored. A maximized window is left maximized. Focus does not call `SW_RESTORE` on a window that is already maximized.

## Exit codes

| Code | Meaning |
| --- | --- |
| 0 | The command completed |
| 1 | Invalid argument, launch error, shared runtime, or identity mismatch |
| 3 | Unsupported machine kind |
| 4 | Start found the machine already running, or focus found no window or could not focus it |
| 5 | The host exited or the socket did not become ready |
| 6 | Stop timed out and the owned process is still alive |

## Proof on this VM

Windows Server 2022. Host and CLI built in `C:\tmp\wawona-w256-003`. This proof is from the uncommitted tree on top of `eaa4101117c6045d7c3d0841bdd3dad67381ee8d`.

```text
wawona-machine-session start --id "bad id" ...
{"ok":false,"error":"machine id may contain only letters, digits, dot, underscore, and hyphen"}
exit 1

wawona-machine-session start --id local-a --kind ssh ...
{"ok":false,"id":"local-a","state":"unsupported","kind":"ssh"}
exit 3

wawona-machine-session start --id local-a --runtime C:\tmp\w256-session-proof\rt-a --host C:\tmp\w256-session-proof\missing.exe
{"ok":false,"error":"host binary not found: C:\\tmp\\w256-session-proof\\missing.exe"}
exit 1

wawona-machine-session start --id local-a --decoration csd --runtime C:\tmp\w256-session-proof\rt-a --display wayland-a --host C:\tmp\wawona-w256-003\debug\wawona-windows-host.exe
{"ok":true,"id":"local-a","state":"running","pid":9160,"created":134425679384386753,"decoration":"csd","runtime":"C:\\tmp\\w256-session-proof\\rt-a","display":"wayland-a"}
exit 0

wawona-machine-session start --id local-b --decoration ssd --runtime C:\tmp\w256-session-proof\rt-b --display wayland-b --host C:\tmp\wawona-w256-003\debug\wawona-windows-host.exe
{"ok":true,"id":"local-b","state":"running","pid":8600,"created":134425679385705231,...}
exit 0

wawona-machine-session start --id local-c --runtime C:\tmp\w256-session-proof\rt-a --display wayland-c ...
{"ok":false,"error":"runtime is already owned by another session"}
exit 1
```

A forged record with `created` set to 1 left pid 9160 alive. After the identity-mismatch fix, the same forged stop returned:

```text
{"ok":false,"error":"session process identity does not match the record"}
exit 1
```

The owned host stayed alive and the record stayed in place.

```text
wawona-machine-session start --id local-focus --decoration csd --runtime C:\tmp\w256-session-proof\rt-focus5 --display wayland-focus --host C:\tmp\wawona-w256-003\debug\wawona-windows-host.exe
{"ok":true,"id":"local-focus","state":"running","pid":8840,"created":134425682160695032,...}
exit 0
```

`gtk4-demo` then connected on `wayland-focus`.

```text
wawona-machine-session focus --id local-focus
{"ok":true,"id":"local-focus","state":"running","pid":8840,"hwnd":236389068,"foreground":236389068,"focused":true}
exit 0
foreground pid 8840

wawona-machine-session stop --id local-focus
{"ok":true,"id":"local-focus","state":"stopped","pid":8840,...}
exit 0
```

Stop of session A left session B running. Stop of B removed only that pid. A start whose host was `where.exe` returned `exited` and exit 5. Unrelated host pid 700 and `gtk4-demo` pid 3608 stayed alive.

`wawona-machine-session start` for `local-ready` returned running in 185 ms after the nonblocking connect completed.
