# EXACT3-INTEGRATION-035 Receipt

- **Exact PR #2 head:** `823e99cbef218e77cd3862b15578079748b2af3d` (`feat/exact3-wawona-platforms-hermes`)
- **Canonical build:** `exact-apple-tool build simulator --app apps/wawona/app.contract core` with `EXACT_IOS_LIB_DIRS` + `EXACT_IOS_XKB_DIR`: `pass (exit 0)`, `executable_bytes: 16935456`, `sha256:861c0f9054c4cf1a74229a725f525646128f1d7732d843bae890c998dc05f63b`. `xkb/` resources packaged directly in bundle ledger (zero manual copy).
- **4 host checks** (`macos`, `web`, `android`, `ios`): all `pass (exit 0)`.

## 1. Hardened `WawonaPresent.swift` (iOS/iPadOS)
- **Runtime isolation:** `mkdtemp` unique `0o700` directory fitting inside the 103-byte `AF_UNIX` `sun_path` limit; serialized `XDG_RUNTIME_DIR` + `WAWONA_XKB_DATAROOT` set/restore under `NSLock`; ownership-scoped cleanup (never deletes foreign sockets or locks).
- **Buffer bounds & pacing:** validates `1 <= w,h <= 8192`, `format in {0, 1}`, `w*4 <= stride <= 8192*4`, overflow-safe `stride * h <= 128 MiB`, `buf.size >= byteCount`; drains at most `4` queued buffers per `CADisplayLink` tick (latest wins, all drained released).
- **Presentation timing & logging:** reports `WWNCoreNotifyDisplayed` inside `CATransaction.setCompletionBlock` (`refresh_ns = 0`, layer commit timing, not hardware scanout). Logs state transitions + first 5 frames (or `WWN_IOS_TRACE=1`).
- **Aspect-fit touch mapping & ownership:** computes `aspectFitRect`, rejects letterbox/outside touches (`touchesRejectedOutside`), tracks `ActiveTouch(id, windowId)` per contact, cancels all active touches on `unmount`, `disconnect`, and `UIApplication.didEnterBackgroundNotification`, and tracks `maxConcurrentContacts` honestly (no multitouch claim unless `>= 2`).
- **State reset:** resets resize dimensions, counters, `activeWindowId`, and `activeTouches` on start/stop/restart.
- **Swift 6 clean:** compiles cleanly under `-swift-version 6`.

## 2. Advertised Wayland Globals Audit
- See `GLOBALS_AUDIT.md`: 150 total globals (`30` core, `72` desktop/privileged WM, `20` GPU/DMABUF/display control, `28` other).
- Recommendation: build `iphonesimulator` / `iphoneos` `libwawona.a` slices with a mobile-only protocol profile instead of `profile-desktop-host`.

## 3. UIKit `display:none` Investigation (`ios_035_*.png`)
- Captured light & dark on both `iPad Pro (11-inch)` and `iPhone 16 Pro` with `hasDisplayNoneInChain` in `ApplierApply.swift` and `opacity=0 pointer-events="none"` removed.
- Finding: the overlapping blue `machines` + `settings` labels at `(0, 0)` still appeared without `opacity=0 pointer-events="none"`, proving they are rendered by a path that bypasses `ApplierApply`'s `isHidden` gate (or overrides it). Restored `opacity=0 pointer-events="none"` in `app.contract:2282` and kept the finding open honestly.

## 4. Explicit Open Gates
- Full product-UI `Machines -> Start -> real client -> Stop -> Repeat` automation inside `Wawona.app` (without standalone proof app) remains open because `exact-apple-tool` simulator runner lacks an interactive tap/script flag (no `agent-device` or `idb` installed locally).
- Multi-contact (`maxConcurrentContacts >= 2`) verification remains open.
- Mobile-profile `libwawona.a` rebuild to strip the 72 desktop/privileged and 20 GPU/DMABUF globals remains open.
- Physical device verification remains open (simulator evidence only).
