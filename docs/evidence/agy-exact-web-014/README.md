# AGY-EXACT-WEB-014 Evidence (web-v17)

Single-band watch chrome, density, and strict full-rectangle mask geometry checkpoint. Canonical `SettingsSectionIcon`, `MachineIcon`, `display`, and `cpu` roles preserved unchanged. Web-native DOM Exact3 lane only; no Apple host edits, no Wayland/SSH/compositor work, no merge or deploy.

## Pins and Artifacts

- Wawona parent commit: `efed9412abf8bfb87a11a975ea3a159a2aef6b50` (branch `agy/exact-web-visual-001`)
- Exact pinned commit: `a8d484b01665148f5dc82fb3311e2a0a872b0b56` (branch `agy/web-host-visual-001`, unchanged)
- `web-v17/index.html` SHA256: `10184e98c7e5034ce1eecde0286b687d892ccb53f93dc1eb6297e7e70d547a7d`
- `web-v17/exact-modules.mjs` SHA256: `3448eaa6da0e6a8c13304c6fa1d94d7af9a2f4e8005efb74ff378324d5403417`
- `web-v17/routes.json` SHA256: `7ebe008e8aecf29f46b4be27db17a3c39974bf36a88efc9a3f498c6933b5ed5e`
- `web-v17.json` SHA256: `44ee90d365e5f646e20ada7ec86c7b0e3cc00f01dfb19697da63482cfb35619c`

## Changes

- `apps/wawona-exact3/app.contract`:
  - Collapsed the two-band watch chrome (`[Search] [+] [Settings]` + `[All | Pinned] [...]`) into ONE single centered 2-button bar inside the unified `CatalogControls` component: primary blue `Add` (`34x34`) and `...` `Machines menu` (`34x34`) popover containing `Search`, `Settings`, `All machines`, `Pinned only`, `Sort by name/kind/status`, `Ascending/Descending`, and `All tags` + tag filters.
  - Hidden `wawona-machines-header` on `isUltraCompact` except when `searchOpen` is true so `firstRow.y` dropped from `109` to `75` (above vertical midpoint on `192x192`, `227x227`, and `240x240`).
  - Added `padding-bottom: 36` on `wawona-machines-list-wrap` and `wawona-settings` scroll containers on `isUltraCompact` so the last row in both lists scrolls cleanly above the chin.
  - Enlarged `watch-settings-back` from `26x26` to `32x32`.
  - Preserved `SettingsSectionIcon`, `MachineIcon`, `display`, and `cpu` unchanged.
- `apps/wawona-exact3/tests/watch-mask-audit.mjs`:
  - Upgraded from center-only containment to full 4-corner rectangle boundary checks against circle (`192`, `227`) and flat-tire (`240`, `chin=22`) safe geometry.
  - Enforced `firstRow.y < height / 2`, `maxRowGap <= 8`, and scroll-to-last reachability above the chin.
  - Verified all `#catalog-options` menu actions (14 items), `Pinned only` filtering (`pinnedCount: 2`), `184x224` wrapping (`Apple Container`), Settings `Display`/`Graphics` SVG icons, and Settings scroll-to-last (`Dependencies` reachable at `bottom: 171 <= 224`).

## Verification Commands and Outcomes

- `exact check web apps/wawona-exact3/app.contract`: exit 0 (pre-existing warnings only).
- `exact check ios apps/wawona-exact3/app.contract`: exit 0 (pre-existing warnings only).
- `exact check macos apps/wawona-exact3/app.contract`: exit 0 (pre-existing warnings only).
- `exact --static-web build apps/wawona-exact3 --out $SCRATCH/web-v17 --json`: exit 0.
- `bun apps/wawona-exact3/tests/watch-mask-audit.mjs $SCRATCH/web-v17`: exit 0 (`{"ok":true}`).
  - `round-192` (`R=96`): `machine-add` (`x:57, y:12, w:34, h:34, maxDist:92.6`), `watch-actions-open` (`x:101, y:12, w:34, h:34, maxDist:92.6`), both `allCornersSafe: true`; `firstRow.y: 75` (`< 96`); `fullyVisibleRows: 3`; `maxRowGap: 0`; `lastRowAfterScroll: {y:105, bottom:139, visibleAboveChin:true}`.
  - `round-227` (`R=113.5`): header buttons `maxDist: 108.7` (`allCornersSafe: true`); `firstRow.y: 75`; `fullyVisibleRows: 4`; `maxRowGap: 0`; `lastRowAfterScroll: {y:140, bottom:174, visibleAboveChin:true}`.
  - `flat-tire-240` (`R=120, chin=22`): header buttons `maxDist: 114.8` (`allCornersSafe: true`); `firstRow.y: 75`; `fullyVisibleRows: 4`; `maxRowGap: 0`; `lastRowAfterScroll: {y:153, bottom:187, visibleAboveChin:true}`.
  - `184x224` rect: `hOverflow: false`, `appleText: "Apple Container"`, `appleWrapped: true`, `firstRowY: 75`.
  - Menu & Settings: `menuItemCount: 14`, `pinnedCount: 2`, `displayHasSvg: true`, `graphicsHasSvg: true`, `lastRowBottom: 171`, `lastRowReachable: true`.
- `bun /tmp/wawona-web-watch-audit.vvmZhF/watch-audit.mjs $SCRATCH/web-v17 $SCRATCH/watch-v17`: exit 0 (`hOverflow: false`, `hasBottomBar: false` across all 6 viewports).
- `bun /tmp/wawona-web-watch-audit.vvmZhF/shape-audit.mjs $SCRATCH/web-v17 $SCRATCH/watch-v17`: exit 0.
- `bun apps/wawona-exact3/tests/web-visual-audit.mjs $SCRATCH/web-v17 $SCRATCH/shots-v17`: exit 0, 29/29 checks passed, `consoleErrors: 0`, `pageErrors: 0`.

## Visual Inspection Summary

- `masked-round-192-machines.png`: single `34x34` blue `+` and `...` button clear the rim on all 4 corners; 3 complete rows (`Apple Container`, `Desktop Linux`, `Lab box`) sit cleanly inside with zero section gap.
- `masked-round-227-machines.png` and `masked-flat-tire-240-machines.png`: all 4 machine rows visible above the bottom edge / flat-tire chin.
- `watch-rect-184x224-machines.png`: all 4 machine rows visible; `Apple Container` wraps cleanly onto 2 lines without truncation.
- `masked-round-192-settings.png` and `masked-round-227-settings.png`: crisp `< Settings` header inside the rim with canonical `Display` monitor, `Input` sliders, and `Graphics` chip icons.

## Honest Gaps and Scope Notes

- Watch `machine-add` and `watch-actions-open` are `34x34` CSS px on `<=280` viewports because two `44x44` buttons with `gap=10` (`98px` wide) at `y=12` on a `192px` circle (`R=96`) reach `hypot(49, 84) = 97.2 > 96` and clip the rim. Phone/tablet/desktop controls remain `44x44+`.
- In `round-192` initial scroll position, the 3rd row (`Lab box`) bottom corner lies outside the circular safe edge until scrolled up; `lastRowAfterScroll` proves the last row scrolls completely inside.
- Captures are Web DOM responsive viewports with diagnostic shape masks only, not native watchOS, Wear OS, or AsteroidOS hardware captures.
- Pre-existing host check blockers unchanged: `windows` (CLI unsupported), `linux` (module+worker limit), `android` (missing `modules/wawona-present/android/`).
- `exact/web/tests/nodes-chrome.json` remains unedited (offline dev-dep `brotli v9.1.5` uncached).
- `apps/wawona-exact3/data/src/fuzzy.rs` Rust unit tests cannot run standalone in this worktree without `exact-data-seam` path resolution.
