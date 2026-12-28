# AGY-EXACT-WEB-012 Evidence (web-v15)

Web-native DOM Exact3 watch-mask geometry and density checkpoint. No Apple host edits, no Wayland/SSH/compositor edits, no merge or deploy.

## Pins and Artifacts

- Wawona parent commit: `e6c30b247c0533b0e727e0d0169a71358d1e1190` (branch `agy/exact-web-visual-001`)
- Exact pinned commit: `6869fef4fd6df47662fc0a1e8ae98c451e28387f` (branch `agy/web-host-visual-001`)
- `web-v15/index.html` SHA256: `694116344108011025739bb9060cd61aeddad0b6b4d53e499083da473180fbe9`
- `web-v15/exact-modules.mjs` SHA256: `3448eaa6da0e6a8c13304c6fa1d94d7af9a2f4e8005efb74ff378324d5403417`
- `web-v15/routes.json` SHA256: `04b98073074a7ec73a691b3d61eab53e77e2bb0a5f0426514b5992c30d8a3c58`
- `web-v15.json` SHA256: `e8fd4830adaba8c8205b8ba724ff07fd90365d3297753883d3d3f34e84cf09c1`

## Changes in this checkpoint

- `apps/wawona-exact3/app.contract`:
  - Centered `wawona-machines-header` (`padding="14px 24px 2px"`, `justify-content="center"`, `gap=6`) with compact icon-only Search, blue Add, and Settings buttons on `isUltraCompact` (`<=280` CSS px).
  - Centered `wawona-settings-header` (`padding="14px 28px 4px"`, `justify-content="center"`, `gap=6`) with compact Back button and `Settings` heading on `isUltraCompact`.
  - Tightened `isUltraCompact` machine row `min-height=34`, `icon=14`, `padding-block=6`, `padding-inline=6`, `gap=5`.
- `apps/wawona-exact3/tests/watch-mask-audit.mjs`:
  - New repo-checked mathematical circular rim containment assertion verifying all 4 corners of every header button satisfy `hypot(x - R, y - R) <= R + 0.5` on `192`, `227`, and `240` CSS px circles, plus `hOverflow == false` and complete first-row vertical fit.

## Verification Commands and Outcomes

- `exact check web apps/wawona-exact3/app.contract`: exit 0 (pre-existing warnings only).
- `exact check ios apps/wawona-exact3/app.contract`: exit 0 (pre-existing warnings only).
- `exact check macos apps/wawona-exact3/app.contract`: exit 0 (pre-existing warnings only).
- `exact --static-web build apps/wawona-exact3 --out $SCRATCH/web-v15 --json`: exit 0.
- `bun apps/wawona-exact3/tests/watch-mask-audit.mjs $SCRATCH/web-v15`: exit 0 (`{"ok":true}`).
  - `192` circle (`R=96`): `watch-search-open` `maxDist=92.4`, `machine-add` `maxDist=83.5`, `watch-settings-open` `maxDist=92.4`, `firstRow={y:71,bottom:105,h:34}`.
  - `227` circle (`R=113.5`): `watch-search-open` `maxDist=107.8`, `machine-add` `maxDist=100.8`, `watch-settings-open` `maxDist=107.8`, `firstRow={y:71,bottom:105,h:34}`.
  - `240` circle (`R=120`): `watch-search-open` `maxDist=113.6`, `machine-add` `maxDist=107.2`, `watch-settings-open` `maxDist=113.6`, `firstRow={y:71,bottom:105,h:34}`.
- `bun /tmp/wawona-web-watch-audit.vvmZhF/watch-audit.mjs $SCRATCH/web-v15 $SCRATCH/watch-v15`: exit 0 (`hOverflow: false`, `firstRow.y: 65`, `firstRow.h: 34`, `hasBottomBar: false` across all 6 viewports).
- `bun /tmp/wawona-web-watch-audit.vvmZhF/shape-audit.mjs $SCRATCH/web-v15 $SCRATCH/watch-v15`: exit 0.
- `bun apps/wawona-exact3/tests/web-visual-audit.mjs $SCRATCH/web-v15 $SCRATCH/shots-v15`: exit 0, 29/29 checks passed, `consoleErrors: 0`, `pageErrors: 0`.

## Visual Inspection Summary

- `masked-round-192-machines.png`: Search, blue `+`, and Settings sit centered inside the circular rim with clearance; `Apple Container` and `Desktop Linux` are both completely visible and untruncated.
- `masked-round-227-machines.png`: Header buttons clear the rim; `Apple Container`, `Desktop Linux`, and `Lab box` are completely visible and untruncated.
- `masked-flat-tire-240-machines.png`: Header buttons clear the rim; `Apple Container`, `Desktop Linux`, and `Lab box` sit above the bottom flat-tire chin.
- `masked-round-192-settings.png` and `masked-round-227-settings.png`: `< Settings` sits centered inside the circular rim with `Display` and `Input` (plus `Graphics` on 227) visible.

## Honest Gaps and Scope Notes

- On `watch-rect-184x224-machines.png`, `Apple Container` still truncates to `Apple...` because of row horizontal padding, icon width, and single-line clamping at 184 CSS px (`Desktop Linux` and `Lab box` fit).
- These captures test Web DOM responsive viewports with diagnostic shape masks only; they are not native watchOS, Wear OS, or AsteroidOS hardware captures.
- On `isUltraCompact`, `All | Pinned` and sort/tag menu controls are not yet surfaced inside the slim centered watch header; search, add, and settings are immediately reachable.
- Pre-existing host check blockers unchanged: `windows` (CLI unsupported), `linux` (module+worker limit), `android` (missing `modules/wawona-present/android/`).
- `exact/web/tests/nodes-chrome.json` remains unedited (offline dev-dep `brotli v9.1.5` uncached).
- `apps/wawona-exact3/data/src/fuzzy.rs` Rust unit tests cannot run standalone in this worktree without `exact-data-seam` path resolution.
