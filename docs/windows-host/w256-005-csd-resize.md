W256-005 CSD sequential resize
Host: Windows Server 2022, DISPLAY2 1024x768, scale 1.00
Binary: C:\tmp\wawona-w256-003\debug\wawona-windows-host.exe
Runtime: C:\tmp\w256-005-runtime

Root cause, before the fix:
HWND left down raw=275,334 view=275,334 hit=550x352
seat=275,334 focus_local=275,334 rehit=19,126 global=None
client button 19,126 edge=Left
The button path treated window-local seat coordinates as output coordinates.

After the fix, same CSD window:
right 512x352 -> 528x352
bottom 528x352 -> 528x368
left 528x368 -> 544x368
top 544x368 -> 544x384
bottom-right 544x384 -> 556x396
bottom-left 556x396 -> 568x408
top-right 568x408 -> 580x420
top-left 580x420 -> 592x432
alternate shrink and rapid drags kept the opposite edge fixed
final geometry 526x360 buffer 558x392 origin 16,16

asymmetric inset 8,12,28,20:
right 516x352 -> 532x352
left 516x352 -> 528x352, right edge stayed
top 528x352 -> 528x362, bottom edge stayed
bottom 534x352 -> 534x364

negative origin -4,12:
right 512x352 -> 526x352
geometry 494x320 buffer 526x352 origin -4,12

pointer left the window during a right drag: 512x352 -> 600x352
WM_CANCELMODE stopped the grab: mid 618x352, end 618x352
focus change stopped the grab: mid 528x352, end 528x352
second CSD client stayed 512x352 while the other grew 512x352 -> 528x352
SSD right drag 496x359 -> 516x359, caption remained

timing: before ack and after ack caption=True layered=False 496x359
after commit caption=False layered=True 512x352

Force SSD client request: caption=True layered=False 496x359, geometry server 480x320
mixed: CSD caption=False layered=True 512x352 and SSD caption=True layered=False 496x359

cargo test -p wawona-windows-host --bins exit 0, 6 passed
cargo xtask --help exit 101, 71 errors
