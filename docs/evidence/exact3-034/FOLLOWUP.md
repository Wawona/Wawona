# EXACT3-INTEGRATION-034 Follow-up Verification

- **Exact PR #2 head:** `3a836d8e71b97e19e5eb74b76b1e350e52b1aa2f` (`displayNoneHidden.remove(id)` cleanup + `InsetSearchTextField` `leftViewRect`/`textRect` layout)

## 1. Causal `wl_touch` -> Frame Proof (`iPad Pro 11"` Simulator)

- Raw logs: `wl_touch_receipt.json`, `touch_proof_stderr.log`.
- Sequence:
  1. `FRAME #1 win=1 surf=1 buf=13 size=320x240 rgb=(235,52,52)` (RED), `wl_buffer.release` received.
  2. `TOUCH_DOWN id=0 x=160 y=120 win=1` + `TOUCH_UP id=0 win=1` injected via `WWNCoreInjectTouch*ForWindow` + `WWNCoreInject_touch_frame`.
  3. Wayland wire client received `wl_touch.down(ts=537461660, id=0, x=160.0, y=120.0)` and `wl_touch.up(ts=537461680, id=0)` (`saw_touch: true`).
  4. Strictly after receiving `wl_touch`, client sent `FRAME #2` (`green_after_touch`, `[40, 200, 90]`), `wl_buffer.release` received.
  5. Client sent `FRAME #3` (`blue_resized`, `[45, 110, 245]`, `480x320`), `wl_buffer.release` received.
  6. Stop tore down cleanly (`stopped=true frames=3 released=3 touches=2`). Client errors: `[]`.
- Note: `ios_touch_causal_green.png` was captured after `FRAME #3` landed (`--hold-secs 1.5`); causal ordering is proven by timestamps in `wl_touch_receipt.json` and `touch_proof_stderr.log`.

## 2. Canonical `Wawona.app` Rebuild + `display:none` Regression Check

- Rebuilt canonical `Wawona.app` (`pass`, `exit_code: 0`, `sha256:a60d458bfeba8ea7fe64c32886fbca528bbde8107fec5d7bd35a2e3d95509639`) and bundled `xkb/` inside `.app`.
- Temporarily removing `opacity=0 pointer-events="none"` from `wawona-root-tabs` (`app.contract:2282`) immediately reproduced the overlapping blue `machines` + `settings` labels at `(0, 0)` behind the status bar on both iPad Pro and iPhone 16 Pro.
- Root cause: `displayNone` hides the parent `row role="tablist"`, not orphaned child `button`/`text` labels projected at `(0, 0)`.
- **Action taken:** restored `opacity=0 pointer-events="none"` on `wawona-root-tabs`.
- All 4 Exact host checks (`macos`, `web`, `android`, `ios`): `pass (exit 0)`.

## 3. Inline Search Magnifier Observation

- `InsetSearchTextField.ensureSearchAffordances()` is confirmed present in `symbols.txt`.
- Because `machines-search` and `settings-search` still did not display a magnifying glass on `ios_034b`, the remaining root cause is either `r.search == 0` / `SceneFlag.fieldBare` on inline `input type="search"` outside a `header` or `UIKit` replacing `leftView` inside `applyField`. Needs a targeted snapshot probe.

## 4. PR #269 Read-Only Audit (`ben/shared-profile-atomicity-v54`, `432547919bc2ab62e02bde73ec3d68576bece57c`)

- Fetched read-only; NOT merged or cherry-picked.
- Branched cleanly off `1d604121` (`exact3-025`):
  - `4a3f21cd`: commit profile overrides and navigation only after mutation acknowledgment.
  - `92a8e490`: unified versioned catalog + 10 override arrays with revision-checked atomic replacement (`src/domain/profile_store/exact_catalog.rs`, `modules/wawona-profile-store/web/catalog-store.mjs`).
  - `43254791`: hosted GitHub Actions run `51905369808` receipts (Linux native 5/5 + Chromium 151 / Firefox 153 / WebKit 26.5 strict IndexedDB durability).
- Production manifest integration and Apple/Android/Windows native store adapters remain open in PR #269.
