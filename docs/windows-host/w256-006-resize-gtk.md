W256-006 CSD limits, decoration protocol, and GTK

Host: Windows Server 2022, DISPLAY2 1024x768, scale 1.00
Binary: C:\tmp\wawona-w256-003\debug\wawona-windows-host.exe
GTK: C:\tmp\gtk-wl-build-124b, libgtk-4-1.dll from that tree, libwayland-client-0.dll from the Wayland 1.24.0 prefix. xkbcommon remains the local 1.7.0 library. Ports still pins 1.8.1.

CSD min and max on one window, inset 16:
start 512x352
right drag stopped at 552x352, left edge stayed, client configure 520x320
shrink stopped at 432x352, left edge stayed, client configure 400x320

Eight edges and corners on one CSD window after the min/max clamp:
right 512x352 -> 536x352, left edge stayed
bottom 536x352 -> 536x376, top edge stayed
left 536x376 -> 560x376, right edge stayed
top 560x376 -> 560x400, bottom edge stayed
bottom-right, bottom-left, top-right, and top-left changed only the dragged edges
shrink right and bottom kept the opposite edges
client selected Right, Bottom, Left, Top, BottomRight, BottomLeft, TopRight, TopLeft

Stale resize serial: window stayed 512x352.
Invalid decoration mode 99: client exited with protocol error 3, invalid decoration mode. The host stayed up.
Destroy held the SSD caption until the next commit, then the HWND became layered with no caption.
Recreating the decoration before that commit kept the SSD caption.
A superseded configure serial was acked. The HWND stayed SSD until the later commit, then became CSD.
Force SSD still configured server after a client request. Mixed CSD and SSD windows stayed distinct.

cargo test -p wawona-windows-host --bins exited 0, 6 passed.
cargo xtask --help exited 101, 71 errors, first std::os::unix::fs::PermissionsExt.

GTK 4.24.2 on WAYLAND_DISPLAY=wayland-w256gtk mapped Wawona: GTK Demo (gdi-shm), 828x629, no caption, layered. A pointer click selected Aspect Frame. The search field showed a. The menu became Wawona: Popup (gdi-shm) 206x120, and a click on the parent dismissed it. Running the Clipboard example opened a second window. Closing that window left gtk4-demo and the host running.
The Clipboard example mapped. A Copy click did not change the Windows clipboard, and a later capture of the paste target showed the main demo rather than the example window. Bidirectional clipboard was not confirmed. IME and drag-and-drop were not exercised. The present path was SHM through GDI, not GPU buffer import.
