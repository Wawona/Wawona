# Opt-in scoped pointer candidate

The earlier immutable read-only actual client proof is in exact3-web-006. This
checkpoint adds a separate, expiring control grant and explicit guest
--pointer-seat opt-in. Both are required. The view token alone is insufficient.
The single-surface guest accepts no externally chosen window ID, no global
coordinates, keyboard, scrolling, or multi-touch. It verifies producer
generation, lease sequence, actual selected surface and dimensions before
calling WawonaCore pointer APIs. Host queues are bounded, reset on lease loss
or geometry change, and revoke on expiry, inactivity or overflow. Existing
read-only path remains mandatory.

Local verification: 16 bridge library tests and 8 host tests passed after
adding rate and idle limits. Cargo check of actual guest and actual Wayland
client passed. The hosted suite now runs all three browser engines with both
desktop and touch-phone profiles in read-only and pointer-opt-in mode. The
pointer test must reject the viewer token, grant the separate control token,
and observe a real wl_pointer left press/release on the separate Wayland
client before that client commits a magenta buffer. Chromium, Firefox and
WebKit must all pass. Browser runtime proof remains pending until CI completes.
No hardware GPU, physical handset, scrolling, keyboard, full touch protocol,
complete seat support or North Star qualification is claimed.
