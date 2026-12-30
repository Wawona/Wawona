# W256-007 Windows host gate resize

Host: Windows Server 2022, DISPLAY2 1024x768, scale 1.00
Binary: C:\tmp\wawona-w256-003\debug
HEAD before this note: 7c66f19dccd7b20f25e36cf70571f68723818cba

The Smithay host gate failed on this branch starting at e88e8498. The lab client never requested a decoration mode, so the Auto policy mapped it client-side. CSD windows ignore WM_SIZE, and the gate resize with SetWindowPos left the client at 640x480. The gate then timed out waiting for client.status. Local reproduction on 7c66f19d exited 1 with width=640 height=480 key=0.

The lab client now binds zxdg_decoration_manager_v1 and requests server-side mode. The host still runs with decoration policy auto. After that request the gate passed.

```
$env:WAWONA_GATE_ARTIFACTS = "C:\tmp\wawona-gate-repro2"
C:\tmp\wawona-w256-003\debug\wawona-windows-gate.exe
```

Exit 0. First client status: frames=11 width=784 height=561 pointer=8 key=30 subsurface=1. Second client status: frames=3 width=640 height=480 subsurface=1. Host log: decoration policy auto, then pending ssd, window 640x480 decoration=ssd.

CSD sequential drags on the same rebuilt host, one client, inset 16:

```
start 40,30 512x352
right 512x352 -> 536x352, origin stayed
bottom 536x352 -> 536x376, origin stayed
left 536x376 -> 560x376, left edge moved
top 560x376 -> 560x400, top edge moved
bottom-right, bottom-left, top-right, top-left changed only the dragged edges
right shrink 624x456 -> 604x456, left edge stayed
bottom shrink 604x456 -> 604x436, top edge stayed
```

Client edges: Right, Bottom, Left, Top, BottomRight, BottomLeft, TopRight, TopLeft, Right, Bottom.

Delayed ACK: before ack and after ack caption=True layered=False 496x359. After commit caption=False layered=True 512x352.

Stale resize serial 4 on button serial 5 left the window 512x352.
Invalid mode 99: client logged protocol error 3, invalid decoration mode. The host stayed up.
Destroy held SSD 496x359 until commit, then layered 480x320 with no caption.
Recreate before that commit kept SSD 496x359.
Force SSD: caption=True layered=False 496x359, client geometry server 480x320.
Mixed clients: SSD 496x359 captioned and CSD 512x352 layered.

cargo test -p wawona-windows-host --bins exit 0, 6 passed.
cargo build -p wawona-windows-host --bins exit 0.
cargo xtask --help exit 101, 71 errors, first std::os::unix::fs::PermissionsExt.

GTK clipboard, IME, drop, multi-monitor DPI, and GPU buffer import were not re-proven in this pass. The gate window title reported d3d11-hardware for the SSD lab client. That is SHM present through D3D11, not client GPU buffer import.
