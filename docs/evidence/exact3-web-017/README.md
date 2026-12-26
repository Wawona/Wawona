# Verified real browser client, scoped pointer, scroll, and keyboard

[Run 51914009867](https://github.com/Wawona/Wawona/actions/runs/51914009867) · [Original immutable artifact](https://github.com/Wawona/Wawona/actions/runs/51914009867/artifacts/17899107211)

24/24 profiles through Chromium 151.0.7922.34, Firefox 153.0 and WebKit 26.5 on Linux desktop and emulated touch-phone profiles. Six each read-only, left pointer, ordered continuous scroll axes, and separately granted focused physical-key subset. Real guest, real xdg-shell wl_shm producer, authenticated browser viewer and actual client callbacks; real buffer release and producer lifecycle revocation. All 156 screenshot byte counts and SHA-256 hashes were independently checked against the artifact. Twelve original amber and purple keyboard screenshots, six client logs and the complete profile receipts are committed here.

All four Gecko zoom profiles independently verified that the native browser Ctrl-wheel did not leak axes, the release button remained a visible CSS hit target and a trusted coordinate-converted click reached that exact native control. Wayland callback invariance after release and real producer disconnect passed. Browser keyboard shortcut and focus release gates passed. No synthetic client pixels were substituted for actual Wayland commits.

Source pins are included. Actual linked build 48.114 seconds on the hosted Linux runner; exact no-op 0.148 seconds, no Compiling lines, identical guest/client hashes. Same-mtime changed-source negative passed (stale naive output, corrected fresh workspace output). Detailed raw build log hashes and timings are in the manifest, original logs in the artifact.

This is bounded CPU-backed presentation and input proof on the stated emulated desktop/phone browser profiles, not physical device, GPU import, multitouch, IME, complete protocol, production security certification, or full platform support proof.
