# Windows GTK clipboard

Host: Windows Server 2022, `\\.\DISPLAY2` 1024x768, scale 1.00.
GTK 4.24.2 Wayland build: `C:\tmp\gtk-wl-build-124b`.
Wayland client: 1.24.0, `C:\tmp\w256-clip-proof5\wayland-bin\libwayland-client-0.dll`.
Host binary: `C:\tmp\wawona-w256-003\debug\wawona-windows-host.exe`.
Base commit before this tree: `eaa4101117c6045d7c3d0841bdd3dad67381ee8d`.

The previous host opened the clipboard with a NULL owner and then called `EmptyClipboard`. Microsoft documents that this sets the owner to NULL and makes `SetClipboardData` fail. The host now owns a message-only window, listens with `AddClipboardFormatListener`, and opens the clipboard with that HWND.

Reads use `GlobalSize`, require an even byte count and a NUL inside the allocation, and reject unpaired UTF-16. Writes allocate before `EmptyClipboard`. The clipboard, the global lock, and an untransferred allocation are released on every path. Ownership transfers only when `SetClipboardData` succeeds. A busy clipboard keeps the pending client selection and retries. The host does not open the clipboard on an idle frame, and it does not log clipboard text.

GTK paste also needed the Windows pipe close. The Wayland fd is a HANDLE. The GTK shim now closes that HANDLE, so the reader sees EOF. The client transport holds a sent handle until the peer can copy it, then closes the duplicate.

## Commands

```text
$env:WWN_SMITHAY_RUNTIME = "C:\tmp\w256-clip-proof5\runtime"
$env:XDG_RUNTIME_DIR = "C:\tmp\w256-clip-proof5\runtime"
$env:WAYLAND_DISPLAY = "wayland-clip5"
C:\tmp\wawona-w256-003\debug\wawona-windows-host.exe

$env:GDK_BACKEND = "wayland"
C:\tmp\gtk-wl-build-124b\demos\gtk-demo\gtk4-demo.exe
```

The Clipboard example was opened from the demo list. Fixture writes used a real owner window. Comparisons printed only match and length.

## Results

| Case | Result |
| --- | --- |
| Windows fixture to GTK paste | PASS. Paste row showed `w256-clean-paste` on the cleaned host. |
| GTK Copy to Windows | PASS. After a sentinel write, Copy replaced it with `Copy this!`, length 10. |
| Repeated Copy of the same text | PASS. Both copies matched, and the sequence number advanced. |
| Unicode paste and copy | PASS. Paste showed the Unicode fixture. Copy replaced a sentinel with that same text, length 11. |
| Second GTK client paste | PASS. Paste row showed `w256-second-client`. |
| Empty Unicode clipboard | PASS. Host wrote 0 bytes. Paste showed an empty text row. Host and GTK stayed up. |
| Unsupported format only | PASS. Host stayed up and did not treat the custom format as text. |
| Clipboard held open during Copy | PASS. After the holder closed the clipboard, Windows text matched `Copy this!`. |
| Ownership change | PASS. A later external fixture replaced the host selection, and GTK paste showed `w256-owner-change`. |
| Induced `SetClipboardData` failure | BLOCKED. The failure path frees the untransferred handle. A live `SetClipboardData` failure was not induced. |
| Clipboard contents in the host log | PASS. The cleaned host log did not contain the fixture strings. |

![GTK paste of the Windows fixture](windows-gtk4-clipboard-paste.png)

![GTK paste of the Unicode fixture](windows-gtk4-clipboard-unicode.png)

![Second GTK client paste](windows-gtk4-clipboard-second-client.png)

The same rebuilt host mapped a CSD client at `512x352` and an SSD client at `480x320`. `wawona-windows-gate` exited 0. Sequential CSD edge drags were not re-driven in this pass. IME, drop, and GPU buffer import were not proven here.

A later safety pass kept a pending client write from replacing a newer external selection, including after focus changed. An unsupported external format clears the compositor offer. The record is `docs/windows-host/w256-009-safety.md`.
