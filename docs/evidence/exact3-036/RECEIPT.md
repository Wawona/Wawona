# EXACT3-INTEGRATION-036 Receipt

- **Exact PR #2 head:** `26bc873f4128e42d4b4ea964e809fdea25fac940` (`feat/exact3-wawona-platforms-hermes`)
- **Canonical `Wawona.app` build:** `exact-apple-tool build simulator --app apps/wawona/app.contract core` with `EXACT_IOS_LIB_DIRS` + `EXACT_IOS_XKB_DIR` (`pass`, `exit_code: 0`, `sha256:862c0712df3eda9377a453fd2a6e1ba58e00925680a784558e00983afbb118bd`, `xkb/` packaged natively, restored `opacity=0 pointer-events="none"` guard on `wawona-root-tabs`).
- **4 host checks** (`macos`, `web`, `android`, `ios`): all `pass (exit 0)`.

## 1. End-to-End Native XCUITest Against Canonical `Wawona.app` (Xcode 27.3)
- Runner: `WawonaProductUITests.testMachinesStartPresentStopRepeat()` against `com.aspauldingcode.wawona.exact` on `iPad Pro (11-inch) (4th generation)` simulator.
- Result: **`TEST SUCCEEDED`** (`Executed 1 test, with 0 failures (0 unexpected) in 20.762 seconds`).
- Flow executed inside **canonical `Wawona.app`**:
  1. `xcui_1_machines.png`: clean status bar (restored guard), native sidebar & inspector.
  2. Tapped real `inspector-start` (`Start Bridge`) -> mounted `wwn.compositor.surface`, allocated unique private socket `/tmp/wwnfLxJLB/wayland-0`.
  3. Real Wayland `wl_shm` client connected (`product_wl_client_receipt.json`): `150` globals, committed `red_initial` `[235, 52, 52]` (`wl_buffer.release` in ~6 ms).
  4. Real native XCUITest tap at `(0.5, 0.5)` -> aspect-fit mapped to `(160.0, 120.0)` inside the `320x240` client surface -> client received `wl_touch.down(x=160.0, y=120.0)` + `wl_touch.up` (`saw_touch: true`) -> causally committed `green_after_touch` `[40, 200, 90]` (`wl_buffer.release` in ~5 ms).
  5. Real native XCUITest tap in outer letterbox corner `(0.02, 0.02)` -> **rejected** (zero extra `wl_touch` events delivered).
  6. Client committed `blue_resized` `[45, 110, 245]` `480x320` (`wl_buffer.release` in ~13 ms).
  7. `xcui_2_present_live.png`: shows `Listening`, `apple-container`, `clients=0 · frames=3 · released=3`, `/tmp/wwnfLxJLB/wayland-0`.
  8. Tapped `client-tab-library` -> `inspector-stop` -> `xcui_3_stopped.png` (`Closed session.`, `Start Bridge` restored).
  9. Repeated `inspector-start` -> `xcui_4_repeat.png` (brand-new unique private socket `/tmp/wwnjzYKAE/wayland-0`, full counter reset `frames=0 · released=0`).
  10. Client errors: `[]`.

## 2. Hardening Fixes (`WawonaPresent.swift`)
- Added monotonically increasing `sessionGeneration` checked inside `CATransaction.setCompletionBlock` along with `activeSurfaceId == surfaceId` so stale callbacks after Stop/Start cannot fire `WWNCoreNotifyDisplayed` even if `core` addresses are reused.
- Pinned `activeSurfaceId` inside bounded drain so queued buffers from a second surface are released without silently overwriting the active target's pixels or touch geometry.
- Marker file `wawona-active-socket.txt` is now deleted only when its recorded path matches this instance's owned socket.

## 3. Corrected Globals Audit (`GLOBALS_AUDIT.md`)
- Fixed `034` attribution: `wl_touch` was exercised in the `034` *follow-up* (`wl_touch_receipt.json`) and now in the `036` **canonical product XCUITest** (`product_wl_client_receipt.json`), NOT in the initial `034` run.

## 4. Explicit Open Gates
- Two-contact multitouch verification (`maxConcurrentContacts >= 2`) remains unverified.
- Explicit Rust `WWNCoreStartInDir` C API (replacing `NSLock` + `XDG_RUNTIME_DIR` env mutation) and capability-based mobile protocol profile (default-deny desktop/GPU globals) remain open in the Rust core.
- `wawona-root-tabs` `opacity=0 pointer-events="none"` guard retained until a minimal Exact contract regression isolates the `(0, 0)` override path.
- Physical device verification remains open (simulator evidence only).
