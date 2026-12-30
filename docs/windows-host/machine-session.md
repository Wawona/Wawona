# Windows machine session

This is the compositor-side boundary for Start, Focus, and Stop. It launches a real `wawona-windows-host` process inside a private session directory. It reports `running` only after that process is the recorded process and the Wayland socket accepts a connection.

The Exact GUI branch is not edited here. A GUI can call the command below and read one JSON object from stdout.

## Command

```text
wawona-machine-session start --id ID --decoration default|csd|ssd --runtime DIR [--host PATH] [--display wayland-0] [--kind wayland]
wawona-machine-session launch --id ID --exe PATH [-- ARG...]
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
| `runtime` | string | Canonical parent runtime directory |
| `session` | string | Private session directory created for this start |
| `volume` | number | Volume serial of the session directory |
| `index` | number | File index of the session directory |
| `display` | string | Wayland display basename |
| `stop` | string | Stop file inside the session directory |
| `ready` | string | Readiness file inside the session directory |
| `nonce` | string | Secure random nonce echoed by the host |
| `lock` | string | Session lock file inside the session directory |
| `log` | string | Host log inside the session directory |

`--display` must be one basename: letters, digits, dot, underscore, or hyphen. A path, `..`, or an absolute name is rejected before any runtime file is touched.

`--runtime` is a parent directory. Start creates one child directory with exclusive create, a secure random name, and an `owner` marker. Session files are created with `create_new`. Start does not delete, truncate, or replace files already in the parent. A junction or directory symlink on the parent path is rejected.

The store lock is `store.lock`. The CLI opens it with no sharing and keeps that handle until the command ends. The lock file is not deleted, and a stale pid is not used to remove it. The host creates `owner.lock` inside the session directory with no sharing and holds it for the life of the process.

A machine-session host refuses to bind over an existing socket or lock, and it creates the readiness file with `create_new`.

Records are written to a unique temp file and replaced with `MoveFileExW`.

A live process is the same session only when `OpenProcess`, `GetExitCodeProcess`, and `GetProcessTimes` match both the recorded pid and the recorded creation time. `tasklist` is not used.

## Decoration mapping

| GUI value | Host policy |
| --- | --- |
| `default` | `WWN_DECORATION_POLICY=auto` |
| `csd` | `WWN_DECORATION_POLICY=csd` |
| `ssd` | `WWN_DECORATION_POLICY=force-ssd` |

`ssd` forces server decorations. `csd` prefers client decorations and still lets the client negotiate. `default` leaves the host auto policy.

## States

- `running`: the recorded host pid is alive, the creation time matches, the session readiness file names that pid, creation time, and nonce, and an AF_UNIX connect succeeds. This host state is separate from the application state.
- `app`: `none` until launch, `starting` while the recorded application pid and creation time are alive but that process has not mapped a toplevel, `running` only when the host snapshot names a mapped toplevel whose Wayland client peer pid is the launched process or a verified descendant, and `exited` when the recorded application process is gone. A visible host window title is not application identity. Host state stays separate, and another connected client does not make the launched application `running`.

Launch takes an explicit executable and argument vector. It does not pass the command through a shell. The application is started with the session `WAYLAND_DISPLAY` and `XDG_RUNTIME_DIR`. Launch returns exit 0 only after the launched process identity matches and that client's mapped toplevel is published. A corrupt `app.json` is an error. It is not treated as no application.
- `starting`: the owned process is alive but the socket is not ready. Start returns this only after the wait expires, with exit code 5.
- `exited`: the record exists but the owned process is gone.
- `stopped`: no record, or stop completed and removed the record.
- `unsupported`: `--kind` is not `wayland`. SSH is not implemented.

A runtime directory can belong to only one live session. Start refuses a second session on the same runtime.

The host is launched with the CLI standard handles marked non-inheritable, so a caller that captures stdout does not wait on the host.

## Stop

Stop first asks the launched application to close. If that application has a mapped toplevel, the CLI writes a unique close request scoped to the recorded host pid, creation time, session nonce, and window id. The host watches only the `close` directory, rejects a malformed, unscoped, or reparse request, and sends `xdg_toplevel.close` for an owned window. A stale snapshot or publication error is not used to choose that window. Stop waits up to 3 seconds for the recorded pid and creation time to exit. If the process is still alive, stop ends only that verified process and verified descendants, checks `TerminateProcess`, and waits for exit. A failed cleanup returns an error and leaves the tracking record. Stop then writes the session stop file only after the session directory identity and owner marker match the record and the live process creation time matches the record. The host asks its UI thread to quit. Stop returns success only after that owned process is gone. If the pid is alive but the creation time does not match, stop returns an error and leaves the process and the record alone. Stop does not kill an established session when the wait expires. It returns exit code 6. Cleanup removes only files inside the verified session directory. A failed start that already spawned a host ends that spawned process if it ignores the stop file, then removes only the directory created for that start. A process that is not the launched application or a verified descendant is left running.

## Focus

Focus requires a running owned session. When the launched application is `running`, focus uses the HWND published for that client's mapped toplevel. It does not search by window title. When no application is launched, focus may use a visible window of the owned host process. Focus attaches to that window thread and checks `GetForegroundWindow`. A minimized window is restored. A maximized window is left maximized. Focus does not call `SW_RESTORE` on a window that is already maximized.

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
