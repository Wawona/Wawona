# AGY-EXACT-WEB-013 Evidence (web-v16)

Canonical Settings section semantics and watch functional completeness checkpoint. Web-native DOM Exact3 lane only; no Apple host edits, no Wayland/SSH/compositor work, no merge or deploy.

## Pins and Artifacts

- Wawona parent commit: `396873bd08f31731ee80247d062af95a21691f93` (branch `agy/exact-web-visual-001`)
- Exact pinned commit: `a8d484b01665148f5dc82fb3311e2a0a872b0b56` (branch `agy/web-host-visual-001`; adds portable `display` and `cpu` roles in `kernel/tables/schema.json`)
- `web-v16/index.html` SHA256: `a4f3cdc20933da51bc013d10344aa1f0eff6ad6e51fe861258c82ac2b8714d29`
- `web-v16/exact-modules.mjs` SHA256: `3448eaa6da0e6a8c13304c6fa1d94d7af9a2f4e8005efb74ff378324d5403417`
- `web-v16/routes.json` SHA256: `7ebe008e8aecf29f46b4be27db17a3c39974bf36a88efc9a3f498c6933b5ed5e`
- `web-v16.json` SHA256: `40dce4ba3a26bb366ff1d2005cafa470cb77a2341c5c0c9d1a512a7c3a2defc1`

## Changes

- Exact `kernel/tables/schema.json` (`a8d484b01665148f5dc82fb3311e2a0a872b0b56`):
  - Added portable role `display` (SF Symbol `display`, monitor vector) and `cpu` (SF Symbol `cpu`, processor/chip vector).
- Wawona `exact3-integration.toml`: updated `pinned_commit` to `a8d484b01665148f5dc82fb3311e2a0a872b0b56`.
- Wawona `apps/wawona-exact3/app.contract`:
  - Added canonical `settingsSectionIcon`, `settingsSectionTint`, `settingsSectionTitle`, `SettingsSectionIcon`, `SettingsCatalogRow`, and `MachineIcon` components.
  - Replaced duplicated icon/tint literals across `SettingsCatalogList` (`native`, `wear`, and `else`), `derive sectionSymbol`, `derive sectionTitle`, `wawona-machines-rows`, and `MachineSidebarRow`.
  - Updated `Display` to `symbol:display` (monitor), `Graphics` to `symbol:cpu` (processor/chip), and desktop machine fallback to `symbol:display`.
  - On `isUltraCompact` (`<=280` CSS px):
    - Flattened `Pinned` / `Machines` into one `<section>` so there is zero empty section gap below `Desktop Linux` (`maxRowGap: 0`).
    - Restored compact `CatalogControls` (`All | Pinned` + `...` Sort/Direction/Tags popover menu) directly beneath the centered header row.
    - Tightened `SettingsCatalogRow` compact spacing (`padding="7px 10px"`, `min-height=34`, `icon=15`, `gap=8`).
    - Added `wrap=true` on `MatchName` so `Apple Container` wraps cleanly at `184x224` instead of truncating.
- Wawona `apps/wawona-exact3/tests/watch-mask-audit.mjs`:
  - Checks all 3 header buttons strictly inside the circular rim (`hypot(x - R, y - R) <= R + 0.5`).
  - Checks `scope-all`, `scope-pinned`, and `machine-options` center hit positions inside the circle.
  - Checks visible machine rows, `maxRowGap <= 8`, `184x224` wrapping (`Apple Container`), `All | Pinned` filtering (`pinnedCount: 2`), and Settings `Display`/`Graphics` SVG icon rendering.

## Verification Commands and Outcomes

- `PATH="/opt/homebrew/opt/lld/bin:$PATH" cargo build --manifest-path ../exact/Cargo.toml --offline --bin exact`: exit 0 (54.42s).
- `exact check web apps/wawona-exact3/app.contract`: exit 0 (pre-existing warnings only).
- `exact check ios apps/wawona-exact3/app.contract`: exit 0 (pre-existing warnings only).
- `exact check macos apps/wawona-exact3/app.contract`: exit 0 (pre-existing warnings only).
- `exact --static-web build apps/wawona-exact3 --out $SCRATCH/web-v16 --json`: exit 0.
- `bun apps/wawona-exact3/tests/watch-mask-audit.mjs $SCRATCH/web-v16`: exit 0 (`{"ok":true}`).
  - `192` circle (`R=96`): header `maxDist` `92.4 / 83.5 / 92.4`, controls `centerDist` `55.2 / 32 / 57.7` (all inside circle), `fullyVisibleRows: 2`, `maxRowGap: 0`.
  - `227` circle (`R=113.5`): header `maxDist` `107.8 / 100.8 / 107.8`, controls `centerDist` `66.9 / 49.5 / 68.9`, `fullyVisibleRows: 3`, `maxRowGap: 0`.
  - `240` circle (`R=120`): header `maxDist` `113.6 / 107.2 / 113.6`, controls `centerDist` `71.8 / 56 / 73.7`, `fullyVisibleRows: 3`, `maxRowGap: 0`.
  - `184x224` rect: `hOverflow: false`, `appleText: "Apple Container"`, `appleWrapped: true`, `firstRowBottom: 153`.
  - Functional checks: `pinnedCount: 2` after clicking `scope-pinned`, Settings `displayHasSvg: true`, `graphicsHasSvg: true`, `displayH: 34`.
- `bun /tmp/wawona-web-watch-audit.vvmZhF/watch-audit.mjs $SCRATCH/web-v16 $SCRATCH/watch-v16`: exit 0 (`hOverflow: false`, `hasBottomBar: false` across all 6 viewports).
- `bun /tmp/wawona-web-watch-audit.vvmZhF/shape-audit.mjs $SCRATCH/web-v16 $SCRATCH/watch-v16`: exit 0.
- `bun apps/wawona-exact3/tests/web-visual-audit.mjs $SCRATCH/web-v16 $SCRATCH/shots-v16`: exit 0, 29/29 checks passed, `consoleErrors: 0`, `pageErrors: 0`.

## Visual Inspection Summary

- `desktop-settings-light.png` and `phone-settings-light.png`: identical canonical icons across wide and phone (`Display` monitor, `Input` sliders, `Graphics` CPU/chip, `Env Vars` list, `Tags` hashtag, `Permissions` person, `Bridge` link, `SSH` lock, `About` info, `Dependencies` package).
- `masked-round-192-settings.png` and `masked-round-227-settings.png`: same canonical icons with compact 34px row spacing; `Display`, `Input`, `Graphics` (plus `Env Vars` on 227) fit inside the circular rim.
- `masked-round-192-machines.png`, `masked-round-227-machines.png`, `masked-flat-tire-240-machines.png`: header and `All | Pinned` + `...` filter controls clear the rim; `maxRowGap: 0` eliminates the previous section gap.
- `watch-rect-184x224-machines.png`: `Apple Container` wraps cleanly onto 2 lines without truncation; `Desktop Linux` and `Lab box` are completely visible.

## Honest Gaps and Blockers

- These captures test Web DOM responsive viewports with diagnostic shape masks only; they are not native watchOS, Wear OS, or AsteroidOS hardware captures.
- `watch-mask-audit.mjs` uses `hypot` center reachability for lower rows and controls; native bezel/crown wheel scrolling and OS-specific safe-area insets are not simulated by Chromium.
- `scope-all`, `scope-pinned`, and `machine-options` on `isUltraCompact` are sized for circular fit (`26-32px` visible height), smaller than 44px phone targets.
- Pre-existing host check blockers unchanged: `windows` (CLI unsupported), `linux` (module+worker limit), `android` (missing `modules/wawona-present/android/`).
- `exact/web/tests/nodes-chrome.json` remains unedited (offline dev-dep `brotli v9.1.5` uncached).
- `apps/wawona-exact3/data/src/fuzzy.rs` Rust unit tests cannot run standalone in this worktree without `exact-data-seam` path resolution.
