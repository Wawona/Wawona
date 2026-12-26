# Source-only Android local Wayland SHM presentation candidate

No native Android link/runtime claim. Stacked on startup draft #276; not a PR while startup package proof is running.

- Shared CPU copy helper: 3/3 isolated actual Rust tests, covering actual quadrant bytes, source/destination row padding, ARGB premultiplied alpha, XRGB opaque, checked stride/geometry/overflow/truncation with destination unchanged on refusal.
- Reused genuine Web xdg-shell/wl_shm client source 5fe857a485266467a2cc8cb5a93851547e5e6bee (not host synthetic image). Parameterized admitted UnixStream from WawonaCore and cancellation/actual client commit+release progress. Standalone real wayland-client 0.31.15/wayland-protocols 0.32.13 actual Cargo check passed; no native client execution claimed here.
- Actual NDK official native-window buffer layout and pixel stride, acquired reference, lock/post, validated actual native format, independently bounded stop, and no callback falsely promising display. Source adapter itself has not been type-checked against current core or NDK.
- Build feature android-local-shm-proof explicitly opt-in via WAWONA_ANDROID_LOCAL_SHM_PROOF=1; default false. Proof worker uses the existing WawonaCore and a private admitted local socket. The two real SHM client updates may only be acknowledged as buffer-consumed after successful checked native copy and post. No display feedback. No second compositor or fake remote transport.
- Capture actual yellow and quadrant frames from product in a disposable emulator, independently verify client protocol commit/release and pixel colors, then exercise surface destruction/resize before claiming a proof pass. No keyboard/IME, live Wayland input, remote transport, multi-window scene, GPU import or physical scanout yet.
