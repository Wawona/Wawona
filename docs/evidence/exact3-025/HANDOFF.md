# Exact 3 macOS Closeout & Cross-Platform Convergence Handoff

Checkpoint: `EXACT3-INTEGRATION-025`
Exact PR #2 (`Wawona/exact`, `feat/exact3-wawona-platforms-hermes`): `75bdb420d9406ffa33b0328dfd855e8c7a7094ab`
Wawona PR #257 (`Wawona/Wawona`, `feat/exact3-bridge-matrix-guide`): pinned to `75bdb420d9406ffa33b0328dfd855e8c7a7094ab`

## Verified macOS State (`v54`)
- Build & sign: `MACOS_V54_RC=0`, `CODESIGN_V54=OK` (`/tmp/exact3-wawona-macos-v51/Wawona.app`, ad-hoc signed, `--verify --deep --strict`).
- All 4 Exact host checks: `macos`, `web`, `android`, `ios` all `rc=0 errors=0 warnings=0`.
- Pure Contract gates: `symbol:sf/* = 0`, `wayland-present = 2` genuine compositor sites (`L2054`, `L2255`) + `use` import (`L9`).
- Shared connection classification fixed (`L1667`, `L1685`): `m.scope == "CONTAINER" ? "Container" : m.kind == "PORT" ? "Local" : "Remote"`.
- Disclosure chevrons: direct single-view `SceneImageView.setDisclosureSpec(collapsed:pointSize:11.0,weight:.semibold)` matching Finder 2x Retina (`20x12px`, `solid=72px`), `AXExpanded` wired on `SceneBoxView`, hover/focus reveal for both expanded and collapsed headers.
- `NSToolbar` crash fixed (`host/macos/swift/Chrome.swift:85-90`): `insertAt = min(index, toolbar.items.count)`.
- Probe receipts (`RESTORED_ORIGINAL_DEFAULTS_EXACT`):
  - `exact3-023`: `15/15` content-level assertions passed (including `session_start_library_stop`).
  - `exact3-024`: `11/11` strengthened assertions passed (neutral `Gray` tag create/relaunch/delete, unique Settings content, 2x repeated `Start -> Library -> Stop`, `add_save_disposable` + relaunch).
  - `exact3-025`: `7/7` closeout assertions passed (`connection_classification`, `failed_save_pipe_error`, `failed_save_cancel_rollback`, `assign_neutral_tag_to_machine`, `assigned_neutral_persisted`, `clear_optional_tag_save`, `cleared_tag_persisted_relaunch`).
  - AppKit reference lab (`exact3-021/lab_receipt.json`, extracted from the original `exact3-021/lab_receipt.raw.log`; see `exact3-021/lab_receipt.provenance.json`): `LAB_RC=0`, `failures=[]`, 7 divider positions (`180-320pt`), 4 resize sweep sizes.

## Screenshots
- [v54_closeout_dark.png](v54_closeout_dark.png) (`1102x814`)
- [v54_closeout_light.png](v54_closeout_light.png) (`1102x814`)
- [v53_neutral_tag_dark.png](../exact3-024/v53_neutral_tag_dark.png) (`1102x814`, hollow ring `NeutralTest`)
- [v53_neutral_tag_light.png](../exact3-024/v53_neutral_tag_light.png) (`1102x812`, hollow ring `NeutralTest`)

## Cross-Platform Convergence Status (`ALL_TARGETS`)
| Track | Status | Notes / Next Action |
|---|---|---|
| macOS (`Exact #2` + `#257`) | Ready for independent review | `v54` signed, 4-host green, closeout complete |
| Web (`#260`) | Contract green (`0 errors`) | Converge onto `75bdb420d9`, verify live runtime & bridge WS |
| Android (`#261`) | Contract green (`0 errors`) | Materialize NDK/JNI `libwawona.so`, test `apksim` + Compose host |
| iOS / iPadOS | Contract green (`0 errors`) | Link `ibex3` simulator host pack & prove real Wayland frames |
| Windows (`#256`) | Owned separately by Ben | Consume `apps/wawona-exact3/` handoff & pin `75bdb420d9` |
| Linux (`#258` / `Exact #3`) | Owned separately | Converge onto `75bdb420d9` |
| AsteroidOS (`Exact #4`) | Owned separately | Wearable QML/Exact host bring-up |
| Wear OS / watchOS / tvOS / visionOS | Planned / separate | Host primitives & form-factor layouts after core convergence |

## Remaining External Blockers
- Physical pointer hover-on/off, live divider drag, and 8-edge outer-window resize remain TCC `-1719` blocked under `osascript` System Events (in-process probes and native lab receipts are reported separately and never claimed as physical pointer proof).
- No merge, no force-push, no self-grade.
