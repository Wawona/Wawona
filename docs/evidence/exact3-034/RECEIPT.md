# EXACT3-INTEGRATION-034 Receipt

- **Exact PR #2 commit:** `9d74c15faf65b206a885f339e16baba3519a71a5` (`feat/exact3-wawona-platforms-hermes`)
- **Executable:** `target/skelios/simulator-wawona-core-release/Wawona.app/Wawona` (`16918928` bytes, `sha256:43cbe68187a05134f69e99118e89f4b5bc2c253dcc40c4f649fdb593dd6f5260`, `arm64`, `LC_BUILD_VERSION platform 7`, `minos 17.0`)
- **Environment:** Simulator only (`iPad Pro (11-inch) (4th generation)` iOS 17.0 `9A27F150-F775-4F0E-8BCF-D7E58F645207`, `iPhone 16 Pro` iOS 18.0 `D349760C-F216-4EED-BAA7-29A62CC48777`). Not physical device verification.

## 1. Linked Rust Compositor Symbols (`libwawona.a` + `libxkbcommon.a`)

- Reproducible config: `host.ios.link` in `app.json` + `EXACT_IOS_LIB_DIRS` env var (zero `/Users/` or `/nix/store/` paths).
- Final `exact-apple-tool` link verdict: `pass` (`exit_code: 0`, `rust:wawona: 1105923`, `rust:smithay: 395292`, `rust:wayland_server: 1304200`, `rust:xkbcommon: 2744`).
- `25/25` `WWNCore*` / `WWNBuffer*` / `WWNString*` symbols linked (`ios_wwn_symbols.txt`).

## 2. Live `wl_shm` Wayland Client Proof (iPad Pro Simulator)

Driven against the unmodified `WawonaPresent.swift` + `libwawona.a` + `libxkbcommon.a` + bundled `xkb` (`WAWONA_XKB_DATAROOT`) in `WawonaIosProof.app` with a real stdlib Python Wayland wire-protocol client (`wl_client_receipt.json`, `ios_proof_stderr.log`):

- **Socket created:** `/tmp/wwn-wwn-proo/wayland-0` (`srwxr-xr-x`, automatic `sun_path <= 100` fallback on simulator).
- **Globals advertised:** `150` real Wayland globals (`wl_compositor v6`, `xdg_wm_base v6`, `wl_shm v2`, `wl_seat v9`, `zwlr_layer_shell_v1 v4`, `zwp_text_input_manager_v3 v1`, etc.).
- **Frame #1 (RED):** `buf=13 size=320x240 rgb=(235,52,52)` -> `wl_buffer.release` received in ~18 ms (`ios_proof_2_red.png`).
- **Frame #2 (GREEN):** `buf=15 size=320x240 rgb=(40,200,90)` -> `wl_buffer.release` received in ~19 ms.
- **Frame #3 (BLUE):** `buf=17 size=480x320 rgb=(45,110,245)` -> `wl_buffer.release` received in ~19 ms (`ios_proof_3_green.png` captured after Frame #3 landed).
- **Resize:** UIView resize triggered `WWN_IOS_PRESENT: RESIZE px=1280x960 scale=2.0 windowId=1`, client received `xdg_toplevel.configure(640, 480)` (`ios_proof_4_blue_resized.png`).
- **Disconnect & Repeated Teardown:** `CLIENTS prev=1 now=0` -> Stop #1 (`stopped=true frames=3 released=3`, socket exists=`NO`) -> Restart `proof-session-2` (socket exists=`YES`) -> Stop #2 (`stopped=true`, socket exists=`NO`).
- **Client errors:** `[]` (zero).

## 3. Stock UIKit Reference Lab & Host Checks

- Captured stock `UISplitViewController` + `UICollectionLayoutListConfiguration(.sidebar)` + `prefersLargeTitles` + `UISearchController` on the same simulators (`uikit_lab_ipadpro_dark.png`, `uikit_lab_iphone16pro_dark.png`).
- Captured linked `Wawona.app` (`ios_034_ipadpro_dark.png`, `ios_034_iphone16pro_dark.png`).
- All 4 Exact host checks (`macos`, `web`, `android`, `ios`): **`pass (exit 0)`**.
- Gated `Apple Container` option on `page.platform == "macos"` (preserving existing stored profiles during edit).

## 4. Open / Explicit Caveats

- Causal native UIKit `wl_touch` -> client color change was not triggered automatically inside `WawonaIosProof.app` (`saw_touch: false`; touch forwarding code paths `WWNCoreInjectTouch*` are linked and wired in `WawonaPresent.swift`).
- `opacity=0 pointer-events="none"` on `wawona-root-tabs` (`app.contract`) kept pending a dedicated automated nested `display:none` visible -> hidden -> visible screenshot test.
- PR #269 commit `432547919bc2ab62e02bde73ec3d68576bece57c` (`ben/shared-profile-atomicity-v54`) is not present in the local Wawona object database; left unmerged and untouched.
- Inline `InsetSearchTextField` magnifier requires a follow-up check on whether `exact` sets `r.search != 0` for non-header `input type="search"`.
- Simulator evidence only; physical device testing remains open.
