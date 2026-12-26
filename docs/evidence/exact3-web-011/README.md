# Explicit continuous scroll-axis candidate

The proven read-only and separate left-pointer lease gates remain mandatory.
A new ScrollSeatHello/ScrollSeatHelloAck extension explicitly negotiates
continuous pointer-axis events. Existing v2 read-only and pointer-only guests
remain compatible; they do not receive axis messages. The Linux guest must
opt in with both --pointer-seat and --scroll-seat. The viewer still needs its
separate expiring control grant, exclusive lease, current generation, surface
and geometry. Signed logical deltas are bounded to 256, rate and queue limits
are enforced, and a surface switch within one producer generation revokes its
lease permanently. Browser wheel events outside the actual image, before or
after a lease, and Ctrl/Meta/Alt wheel gestures remain browser-owned. Browser
pan and pinch zoom are not disabled.

Local pinned Rust fixture: 19 bridge library and 9 actual host tests passed
(28/28). This includes scroll negotiation, bounds, cross-client rejection,
read-only refusal, no stale surface switch, and release reset. JavaScript
syntax checks passed. Real guest/client compilation and causal browser scroll
proof are pending the hosted actual job.

The hosted gate runs Chromium, Firefox and WebKit, desktop and emulated phone,
read-only, pointer-only and explicit scroll profiles (18 profiles). Actual
client must receive exact horizontal=40 and vertical=80 wl_pointer.axis events
after the real magenta commit and buffer release, then commit cyan pixels that
are independently read back by the browser. Browser zoom and post-release
events must not enter the seat. Phone profiles exercise browser-emulated wheel
input, not physical touch or a Wayland touch protocol. No keyboard, GPU,
physical device, or complete platform claim.
