# W256 native Windows drag and drop

Windows Server 2022. Output `\\.\DISPLAY2` 1024x768, scale 1.00. Host and lab binaries built in `C:\tmp\wawona-w256-016` from `7b499e08f9ddb180109affc03c043789ee6fae5e`.

This is a native OLE drag, not a clipboard paste. The source calls `DoDragDrop`. Each non-popup host window registers an `IDropTarget`. Enter uses `QueryGetData` only. The payload is read on drop, bounded to 1 MiB, and queued for the host loop. `CF_HDROP` becomes a `text/uri-list` of absolute `file:///` URIs. The host does not open the dropped files. Relative paths are rejected. Unsupported formats return `DROPEFFECT_NONE` and do not send a Wayland enter. Production logs keep kind, surface, and byte count.

Smithay `start_dnd` owns the server grab and the offer serial. The drop stays scoped to the target window. A validated drop keeps the offer until the client finishes. The lab client keeps that offer when Smithay sends leave after drop, and it roundtrips after `receive` so the Windows handle acknowledgement arrives before the pipe read.

## Commands

```text
cargo build -p wawona-windows-host --bins --target-dir C:\tmp\wawona-w256-016
cargo test -p wawona-windows-host --bin wawona-windows-host --target-dir C:\tmp\wawona-w256-016 -- --test-threads=1
powershell -NoProfile -ExecutionPolicy Bypass -File C:\tmp\w256-dnd.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File C:\tmp\w256-dnd-native.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File C:\tmp\w256-dnd-explorer-shot.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File C:\tmp\w256-dnd-notepad3.ps1
$env:WAWONA_GATE_ARTIFACTS = "C:\tmp\w256-dnd-gate"
C:\tmp\wawona-w256-016\debug\wawona-windows-gate.exe
```

The OLE source starts the drag from a real left-button press. The proof script moves the cursor with `SetCursorPos` and holds the button with `mouse_event`. That is a native mouse drag into the host window.

## Results

`cargo test` exited 0 with 24 tests, including `utf16_requires_nul_and_bound`, `file_uri_encodes_and_rejects_relative`, and `hdrop_builds_uri_list_without_reading_files`.

`C:\tmp\w256-dnd.ps1` exited 0 and printed `DND_OK`.

- Text drop: the client recorded enter, 14 motions, drop, and leave. It received `text/plain;charset=utf-8` payload `w256-dnd-unicode-α` (19 bytes). Final coordinates were `240,120` on the 480x240 client. The source effect was 1, copy. The host logged `dnd enter surface=1 kind=text copy=1` and `dnd drop surface=1 kind=text bytes=19`.
- Leave: the client recorded enter and motion, then leave. `dropped=0` and no payload. The source effect was 0. The host logged `dnd leave surface=2`.
- Unsupported format: the client stayed at `events=start`. The host logged `dnd reject surface=3 reason=unsupported`.
- URI drop: the client received `text/uri-list` `file:///C:/tmp/w256-dnd-missing.txt` (37 bytes). That file did not exist before or after the drop. The host logged `dnd drop surface=4 kind=uri-list bytes=37`.
- Isolation: client A received `w256-dnd-iso`. Client B stayed at `events=start`. This is two clients on one host, not two host sessions.
- Destroy during drag: the client was stopped after enter. The host stayed up and logged `dnd leave surface=7`.
- The host log did not contain the drop payload.

`C:\tmp\w256-dnd-native.ps1` exited 0. An Explorer drag of `w256-explorer-drop.txt` entered the second lab client, recorded 17 motions, and dropped. The client received `text/uri-list` `file:///C:/tmp/w256-dnd-native/files/w256-explorer-drop.txt` (61 bytes). The host logged `dnd enter surface=2 kind=uri-list copy=1` and `dnd drop surface=2 kind=uri-list bytes=61`. The host log did not contain that path. The file still contained `explorer-drop`.

`C:\tmp\w256-dnd-explorer-shot.ps1` exited 0 and repeated the Explorer drop. The client received `file:///C:/tmp/w256-dnd-explorer-shot/files/w256-explorer-drop.txt` (68 bytes). The file still contained `explorer-drop`.

Notepad was not proven. Three automated attempts left the lab client at `events=start`. The later attempts could not confirm that Notepad held the selected text: clipboard copy stayed empty, and `GetWindowText` on the Edit control stayed empty after `WM_SETTEXT`. No host `dnd` line was logged for those attempts.

Wayland to Windows drag is missing. `ClientDndGrabHandler` is empty, and `wawona-wayland-dnd-client` does not call `start_drag`.

This VM is scale 1.00, so a drag across different monitor scales was not proven. The lab client is not GTK. `C:\tmp\gtk-wl-build-124b\demos\gtk-demo\gtk4-demo.exe` and `C:\tmp\wwn-gtk-124-rt` are absent.

## Preservation

`wawona-windows-gate` exited 0 and printed `wawona-windows-gate: pass`. Client status `key=30`.

CSD decoration client exited 0 with `done frames=8 mode=client` and buffer `512x352`. SSD decoration client exited 0 with `done frames=8 mode=server` and buffer `480x320`.

Clipboard and Japanese IME were not rerun in this round. The clipboard listener path was not changed. IME is not complete. Remaining notes for the final gate: `sync_focus` enable edge does not increment generation; queued blur cancellation may fail `accepts` after focus is cleared; `pending_result.remove(0)` is quadratic with a 32k unit bound; `process_key` is a boolean and can mispair a press with a later release.

![Lab client after a native OLE Unicode text drop](windows-dnd-drop-text.png)

![Lab client after the drag left without a drop](windows-dnd-leave.png)

![Lab client after a native OLE file URI drop](windows-dnd-drop-uri.png)

![Lab client after an Explorer file drop](windows-dnd-drop-explorer.png)
