# Windows Machines to compositor interface

GUI-001 owns the Exact Machines window. The compositor agent owns Wayland present, Ports, and GPU transport on Wawona PR #256 (`cursor/windows-native-wayland-present`).

## Current contract

The Windows Machines window can persist:

- machine id, name, type, pin, tag, notes
- SSH host, user, port
- per-machine decorations: `default`, `csd`, or `ssd`
- Open in: empty, `window`, or `tab`

Start does not launch a session. Decorations are stored and shown. PR #256 now negotiates CSD and SSD on the compositor host. This Machines window still only stores the preference.

## Requested adapter

When the compositor host can accept a launch, add one narrow call. Do not fork a second Machines model.

Proposed adapter, owned by the compositor workstream:

```text
wawona_windows_session_start(machine_id) -> status
wawona_windows_session_focus(machine_id) -> status
wawona_windows_session_stop(machine_id) -> status
wawona_windows_session_running(machine_id) -> bool
```

The Exact data source can call that adapter later. Until then the GUI must keep Start honest.

Coordinate through Ben. This GUI branch does not edit `crates/wawona-windows-host` or Ports files.
