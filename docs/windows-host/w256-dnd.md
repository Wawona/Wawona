# W256 native Windows drag and drop

Windows Server 2022. Output `\\.\DISPLAY2` 1024x768, scale 1.00. Host and lab binaries built in `C:\tmp\wawona-w256-016` from `4e1dbc2c5f32456c228a540ebd4bb881659fc46d`.

This is a native OLE drag, not a clipboard paste. The source calls `DoDragDrop`. Each non-popup host window registers an `IDropTarget`. MOVE is never returned. COPY is returned only when the source offered COPY and the Wayland client accepted COPY. Enter uses `QueryGetData` only. The payload is read on drop through a marshaled data object, with at most two GetData workers and a 1500 ms wait. `CF_HDROP` becomes a `text/uri-list` of drive-absolute `file:///` URIs. The host does not open the dropped files. Device paths, `..`, drive-relative paths, and UNC paths are rejected. Unsupported formats, move-only sources, invalid coordinates, a full input queue, a rejected Wayland offer, and a missing offer return `DROPEFFECT_NONE`. Production logs keep kind, surface, and byte count.

Each server offer has its own generation, window, client, seat, MIME list, and immutable payload. A later drag cannot replace the payload of an earlier offer. A validated drop keeps that offer until the client finishes.

## Commands

```text
cargo build -p wawona-windows-host --bins --target-dir C:\tmp\wawona-w256-016
cargo test -p wawona-windows-host --bin wawona-windows-host --target-dir C:\tmp\wawona-w256-016 -- --test-threads=1
powershell -NoProfile -ExecutionPolicy Bypass -File C:\tmp\w256-dnd-safety.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File C:\tmp\w256-dnd-explorer-copy.ps1
$env:WAWONA_GATE_ARTIFACTS = "C:\tmp\w256-dnd-safety-gate"
C:\tmp\wawona-w256-016\debug\wawona-windows-gate.exe
```

The OLE source starts the drag from a real left-button press. The proof script moves the cursor with `SetCursorPos` and holds the button with `mouse_event`. That is a native mouse drag into the host window. The Explorer proof holds Ctrl so the shell offers COPY.

## Results

`cargo build` exited 0. `cargo test` exited 0 with 25 tests, including `utf16_requires_nul_and_bound`, `file_uri_accepts_drive_absolute_and_rejects_unsafe_paths`, `hdrop_requires_alignment_and_double_nul`, and `copy_effect_never_returns_move`.

`C:\tmp\w256-dnd-safety.ps1` exited 0 and printed `SAFETY_OK`.

- Copy text: the client recorded enter, 13 motions, drop, and leave. It received `text/plain;charset=utf-8` payload `w256-safe-copy` (14 bytes) at `240,120`. The source effect was 1, copy. The host logged `dnd enter surface=1 kind=text copy=1` and `dnd drop surface=1 kind=text bytes=14`.
- Move-only native source: the host logged `dnd reject surface=2 reason=move-only`. The client stayed at `events=start`. The source effect was 0. `C:\tmp\w256-dnd-move-source.txt` still existed and still contained `keep-me`.
- Unsupported format: the client stayed at `events=start`. The host logged `dnd reject surface=3 reason=unsupported`. The source effect was 0.
- Malformed HDROP: the client entered and then left. `dropped=0` and no payload. The source effect was 0. The host logged `dnd leave surface=4`.
- Oversize text: the client entered and then left. `dropped=0` and no payload. The source effect was 0. The host logged `dnd leave surface=5`.
- Rejected Wayland offer: the client entered, recorded `leave`, and received nothing. The source effect was 0. The host logged `dnd leave surface=6`.
- Destroy during drag: the client was stopped after enter. The host stayed up. The source effect was 0. The host logged `dnd leave surface=7`.
- Delayed receive: the first drop was held. The client later received `w256-second-offer` (17 bytes) from the second drag, then received `w256-first-offer` (16 bytes) from the held offer. The held payload was not the later drag.
- Isolation: client A received `w256-safe-iso`. Client B stayed at `events=start`. This is two clients on one host, not two host sessions.
- The host log did not contain the drop payloads or the move-source path.

`C:\tmp\w256-dnd-explorer-copy.ps1` delivered an Explorer Ctrl-copy of `w256-explorer-drop.txt`. The client received `text/uri-list` `file:///C:/tmp/w256-dnd-explorer-copy/files/w256-explorer-drop.txt` (68 bytes). The source actions were copy. The host logged `dnd enter surface=1 kind=uri-list copy=1` and `dnd drop surface=1 kind=uri-list bytes=68`. The host log did not contain that path or the file contents. The file still contained `explorer-drop`. The script's final log read raced the host process and exited 1; the drop itself completed, and the later log read found no path or contents.

Notepad was not rerun in this safety round. The earlier automated Notepad attempts never confirmed selected text.

Wayland to Windows drag is missing. `ClientDndGrabHandler` is empty, and `wawona-wayland-dnd-client` does not call `start_drag`.

This VM is scale 1.00, so a drag across different monitor scales was not proven. The lab client is not GTK. `C:\tmp\gtk-wl-build-124b\demos\gtk-demo\gtk4-demo.exe` and `C:\tmp\wwn-gtk-124-rt` are absent.

## Preservation

`wawona-windows-gate` exited 0 and printed `wawona-windows-gate: pass`.

CSD decoration client exited 0 with `done frames=8 mode=client` and buffer `512x352`. SSD decoration client exited 0 with `done frames=8 mode=server` and buffer `480x320`.

Clipboard and Japanese IME were not rerun in this round. The clipboard listener path was not changed. IME is not complete. Remaining notes for the final gate: `sync_focus` enable edge does not increment generation; queued blur cancellation may fail `accepts` after focus is cleared; `pending_result.remove(0)` is quadratic with a 32k unit bound; `process_key` is a boolean and can mispair a press with a later release.

![Lab client after a native OLE Unicode text drop](windows-dnd-drop-text.png)

![Lab client after the drag left without a drop](windows-dnd-leave.png)

![Lab client after a native OLE file URI drop](windows-dnd-drop-uri.png)

![Lab client after an Explorer file drop](windows-dnd-drop-explorer.png)
