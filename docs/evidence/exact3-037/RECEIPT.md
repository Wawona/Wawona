# EXACT3-INTEGRATION-037 Receipt

- **Canonical `Wawona.app`:** `sha256:862c0712df3eda9377a453fd2a6e1ba58e00925680a784558e00983afbb118bd` (Exact PR #2 `26bc873f4128e42d4b4ea964e809fdea25fac940`, `xkb/` packaged via `EXACT_IOS_XKB_DIR`, restored `opacity=0 pointer-events="none"` guard on `wawona-root-tabs`).
- **Committed reusable runner & client source:**
  - `tests/ios-xcuitest/WawonaProductUITests.swift`
  - `tests/ios-xcuitest/HostApp.swift`
  - `tests/ios-xcuitest/wl_shm_handshake_client.py`
  - `scripts/run_ios_xcuitest.sh`
- **Build/run commands:**
  - `EXACT_IOS_LIB_DIRS=... EXACT_IOS_XKB_DIR=... cargo run --locked -p exact-apple-tool -- build simulator --app apps/wawona/app.contract core`
  - `./scripts/run_ios_xcuitest.sh 9A27F150-F775-4F0E-8BCF-D7E58F645207 ipad`
  - `./scripts/run_ios_xcuitest.sh D349760C-F216-4EED-BAA7-29A62CC48777 iphone`

## Bit-Exact Handshake Pixel Results (Both Simulators Passed)

| Step | iPad Pro (11-inch) iOS 17.0 | iPhone 16 Pro iOS 18.0 |
|---|---|---|
| XCUITest verdict | **`TEST SUCCEEDED`** (18.064s) | **`TEST SUCCEEDED`** (30.386s) |
| Socket 1 | `/tmp/wwn3P5BaZ/wayland-0` | `/tmp/wwnmB5lpS/wayland-0` |
| RED initial (`[235, 52, 52]`) | `rgb=(235, 52, 52)` | `rgb=(235, 52, 52)` |
| Native drag (`down` + `motion` + `up`) | `touch_count=19`, all 3 flags `true` | `touch_count=13`, all 3 flags `true` |
| GREEN after touch (`[40, 200, 90]`) | `rgb=(40, 200, 90)` | `rgb=(40, 200, 90)` |
| Host rotation `xdg_toplevel.configure` | `true` (`1194x700`) | `true` (`750x360`) |
| BLUE after rotate (`[45, 110, 245]`) | `rgb=(45, 110, 245)` | `rgb=(45, 110, 245)` |
| Cycle 1 Stop unlinked `SOCK1` | `NO` (unlinked) | `NO` (unlinked) |
| Socket 2 (distinct) | `/tmp/wwn6jGMYF/wayland-0` (`YES`) | `/tmp/wwnxUpS0J/wayland-0` (`YES`) |
| PURPLE on restart (`[165, 75, 225]`) | `rgb=(165, 75, 225)` | `rgb=(165, 75, 225)` |
| Buffers released (full + restart) | `3 + 1` | `3 + 1` |
| Client errors | `[]` | `[]` |

## Explicit Open Gates
- Native Rust `WWNCoreStartInDir` explicit runtime-dir API and default-deny mobile protocol profile (removing the 72 desktop/privileged and 20 GPU/DMABUF globals from mobile `libwawona.a` slices; no claim of 150 supported protocols).
- Two-contact multitouch pinch verification (`maxConcurrentContacts >= 2`) remains unverified.
- Minimal Exact contract regression isolating the `wawona-root-tabs` `opacity=0 pointer-events="none"` guard.
- Physical device verification remains open (simulator evidence only).
- Raw `.xcresult` bundles retained locally at `/tmp/wawona-exact3-037/{ipad,iphone}.xcresult` (omitted from git due to binary size); PNGs, JSON receipts, and `SHA256SUMS.txt` are committed.
