# Machine session adapter

This is the typed contract a GUI can call. The Exact GUI branch is not edited here. GUI actions that start, focus, or stop a local application stay disabled unless the command returns this identity. A window title is not an application identity.

The command is `wawona-machine-session`. Each call prints one JSON object.

## Status

```json
{
  "ok": true,
  "id": "id-a",
  "state": "running",
  "host": "running",
  "app": "running",
  "pid": 8400,
  "created": 134425725023681275,
  "app_pid": 8820,
  "app_created": 134425725122579598,
  "app_client_id": 10,
  "app_peer_pid": 8820,
  "app_window_id": 2,
  "app_hwnd": 86049680,
  "decoration": "default",
  "runtime": "C:\\tmp\\w256-011\\identity\\runtime",
  "session": "C:\\tmp\\w256-011\\identity\\runtime\\id-a-d6f03cf6c43f2e8755969102f901c8e7",
  "display": "wayland-0"
}
```

| Field | Type | Meaning |
| --- | --- | --- |
| `host` | string | Host process state. Independent of `app`. |
| `app` | string | `none`, `starting`, `running`, or `exited`. |
| `app_pid` | number or null | Launched process id. |
| `app_created` | number or null | Launched process creation `FILETIME`. |
| `app_client_id` | number or null | Smithay internal client id for the matched connection. |
| `app_peer_pid` | number or null | OS peer pid from the accepted AF_UNIX socket. |
| `app_window_id` | number or null | Mapped toplevel owned by that client. |
| `app_hwnd` | number or null | Host HWND for that mapped toplevel. |
| `identity_generation` | number or null | Published `clients.json` generation used for the match. |
| `identity_error` | string or null | Snapshot freshness or publication error, if identity could not be trusted. |

`app` is `running` only when `app_client_id`, `app_peer_pid`, `app_window_id`, and `app_hwnd` are present. The peer pid comes from `SIO_AF_UNIX_GETPEERPID`. A client-supplied pid is not used. The peer must be the launched pid with the recorded creation time, or a descendant whose parent chain reaches that live process and whose creation time is not older than the launch. The snapshot generation must match the published status, and the HWND must still belong to the recorded host. A stale snapshot or publication error does not report `app: running`.

## Starting fixture

A launched process that never connects stays `starting` even if another client already has a mapped window.

```json
{
  "ok": true,
  "id": "id-a",
  "state": "running",
  "host": "running",
  "app": "starting",
  "app_pid": 2840,
  "app_created": 134425725035454703,
  "app_client_id": null,
  "app_peer_pid": null,
  "app_window_id": null,
  "app_hwnd": null
}
```

Launch returns exit 5 in that case.

## Corrupt record

```json
{"error":"application record is corrupt","ok":false}
```

The command exits 1. The corrupt file is not treated as `app: none`.

## Focus

Focus of a running application returns the same HWND as `app_hwnd`. Focus while `app` is `starting` does not select another client's window.

## Stop

Stop succeeds only after the launched application and the host have exited and the session record is removed. If the application cleanup fails, the command returns an error and leaves the record.
