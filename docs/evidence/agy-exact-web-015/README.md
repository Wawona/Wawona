# AGY-EXACT-WEB-015 Evidence (web-v18)

Watch-native search and full-screen overflow view replacing floating popover menu, plus pixel-exact Machines/Settings collection geometry parity. Existing symbols (`display`, `cpu`, `SettingsSectionIcon`, `MachineIcon`) preserved unchanged. Web-native DOM Exact3 lane only; no Apple host edits, no Wayland/SSH/compositor work, no merge or deploy.

## Pins and Artifacts

- Wawona parent commit: `0136b946a3fbb36391b7cbf17d7e6ba89c9c8f45` (branch `agy/exact-web-visual-001`)
- Exact pinned commit: `a8d484b01665148f5dc82fb3311e2a0a872b0b56` (branch `agy/web-host-visual-001`, unchanged)
- `web-v18/index.html` SHA256: `bc0a9732fe465e791cdb28265236ea69fd9bb1107c31617b86e92ad4c508e5c9`
- `web-v18/exact-modules.mjs` SHA256: `3448eaa6da0e6a8c13304c6fa1d94d7af9a2f4e8005efb74ff378324d5403417`
- `web-v18/routes.json` SHA256: `7ebe008e8aecf29f46b4be27db17a3c39974bf36a88efc9a3f498c6933b5ed5e`
- `web-v18.json` SHA256: `d4eaf12f181583edbd328689461d09225565006f52b089992ffc3fa0c617abb1`

## Changes

- `apps/wawona-exact3/app.contract`:
  - Added `watchMenuOpen` state and `openWatchMenu`, `closeWatchMenu`, `watchOpenSettings`, `watchScopeMachines`, `watchFilterMachines`, `watchOrderMachines`, `watchDirectMachines` actions.
  - Replaced the floating `<div popover role="menu">` overflow menu on `isUltraCompact` (`<=280` CSS px) with a full-screen scrollable inset-grouped `watch-actions-screen` (`Options` header with `32x32` `<` back button inside circular rim, containing `Search`, `Settings`, `All machines`, `Pinned only`, `Sort: Name/Kind/Status`, `Ascending/Descending`, `All tags`, and tag filters with checkmark indicators).
  - Updated watch search mode (`isUltraCompact && searchOpen`) to hide the extra `[+] [...]` toolbar band, use a single semantic `<` close/back button (`watch-search-close`, no duplicate `x` beside the browser native search clear button), and lower `firstResultY` from `118` to `73` (45px gained).
  - Fixed `MatchName` character-span whitespace collapsing (`white-space="pre"`) so highlighted results preserve spaces (`Apple Container`, `Desktop Linux`).
  - Aligned `wawona-settings` scroll padding (`"2px 4px 36px"`) to match `wawona-machines-list-wrap` (`"2px 4px 36px"`), giving exact `dx=0, dw=0, dh=0` parity between Machines and Settings rows on `round-192`, `round-227`, and `flat-tire-240`.
  - Preserved `display`, `cpu`, `SettingsSectionIcon`, `MachineIcon`, and all `>280px` behavior unchanged.
- `apps/wawona-exact3/tests/watch-mask-audit.mjs`:
  - Added real CDP touch emulation, full-screen overflow assertions (`hasScreen: true`, `hasFloatingPopover: false`, `allFitWidth: true`, `backSafe: true`), search toolbar assertions (`addHiddenDuringSearch: true`, `closeBtnCount: 1`), real `Input.insertText` typing (`Linux`), whitespace preservation (`hasSpaceInDesktopLinux: true`), close-search restoration (`4` rows), scroll-to-last above chin, and `dx/dw/dh <= 1` collection geometry parity between Machines and Settings.

## Verification Commands and Outcomes

- `exact check web apps/wawona-exact3/app.contract`: exit 0 (pre-existing warnings only).
- `exact check ios apps/wawona-exact3/app.contract`: exit 0 (pre-existing warnings only).
- `exact check macos apps/wawona-exact3/app.contract`: exit 0 (pre-existing warnings only).
- `exact --static-web build apps/wawona-exact3 --out $SCRATCH/web-v18 --json`: exit 0.
- `bun apps/wawona-exact3/tests/watch-mask-audit.mjs $SCRATCH/web-v18 $SCRATCH/watch-v18-flow`: exit 0 (`{"ok":true}`).
  - `round-192`: header buttons `maxDist: 92.6 / 96` (`allCornersSafe: true`), `firstRowY: 75`, `fullyVisibleRows: 3`, `maxRowGap: 0`, `menuCheck: {hasScreen:true, hasFloatingPopover:false, itemCount:14, allFitWidth:true, backSafe:true}`, `searchCheck: {addHiddenDuringSearch:true, closeBtnCount:1, inputY:15, firstResultY:73}`, `typedCheck: {query:"Linux", rows:["Apple Container","Desktop Linux"], hasSpaceInDesktopLinux:true}`, `collectionDelta: {dx:0, dw:0, dh:0}`, `lastRowAfterScroll: {y:105, bottom:139, visibleAboveChin:true}`.
  - `round-227`: header buttons `maxDist: 108.7 / 113.5` (`allCornersSafe: true`), `firstRowY: 75`, `fullyVisibleRows: 4`, `firstResultY: 73`, `collectionDelta: {dx:0, dw:0, dh:0}`, `lastRowAfterScroll: {y:140, bottom:174, visibleAboveChin:true}`.
  - `flat-tire-240`: header buttons `maxDist: 114.8 / 120` (`allCornersSafe: true`), `firstRowY: 75`, `fullyVisibleRows: 4`, `firstResultY: 73`, `collectionDelta: {dx:0, dw:0, dh:0}`, `lastRowAfterScroll: {y:153, bottom:187, visibleAboveChin:true}`.
- `bun apps/wawona-exact3/tests/web-visual-audit.mjs $SCRATCH/web-v18 $SCRATCH/shots-v18`: exit 0, 29/29 checks passed, `consoleErrors: 0`, `pageErrors: 0`.

## Fuzzy Search Note (`Linux` matching `Apple Container`)

Global search relevance was intentionally NOT altered in this task. `Apple Container` matches `Linux` under the existing subsequence/field scorer because `Apple Container` contains the subsequence characters `l` and `in` in its name (`App[l]e Conta[in]er`) combined with its paired subtitle/metadata in the existing scorer (`app.ts` / `data/src/fuzzy.rs`). Any tightening of subsequence matching should be done as a dedicated shared search-relevance task with parity tests across Web and portable Rust.

## Visual Inspection Summary

- `round-192-menu.png`, `round-227-menu.png`, `flat-tire-240-menu.png`: centered `< Options` header and full-width scrollable inset-grouped rows (`Search`, `Settings`, `All machines ✓`, `Pinned only`, ...). Zero floating popover clipping.
- `round-192-search.png`: single `<` back button beside search pill, zero duplicate `x`, zero extra `[+] [...]` band, first row at `y=73`.
- `round-192-search-linux.png`: real typed `Linux` preserves spaces (`Apple Container`, `Desktop Linux`) with single native clear button.
- `round-192-settings.png`: exact same inset, width, and row height (`dx=0, dw=0, dh=0`) as Machines.

## Honest Gaps and Next Task

- When a user scrolls down on Machines and opens `Options` (`watch-actions-screen`), both views share the same outer `<scroll>` container (`id=content-${e.id}`), so `Options` can inherit the previous `scrollTop` unless scrolled back to top. A separate scroll container key or reset on entering `watchMenuOpen` is a clean follow-up.
- Captures are Web DOM responsive viewports with diagnostic shape masks only, not native watchOS, Wear OS, or AsteroidOS hardware captures.
- Pre-existing host check blockers unchanged: `windows` (CLI unsupported), `linux` (module+worker limit), `android` (missing `modules/wawona-present/android/`).
- `exact/web/tests/nodes-chrome.json` remains unedited (offline dev-dep `brotli v9.1.5` uncached).
- `apps/wawona-exact3/data/src/fuzzy.rs` Rust unit tests cannot run standalone in this worktree without `exact-data-seam` path resolution.

### Next Task: iPhone Duo (iOS 27.1+) Foldable Web Adaptive Fixtures

Documented as a separate follow-up lane without speculative dimensions, spoofed device support, or duplicate native Astra UI:
- Source authoritative viewport/hinge/safe-area metrics from official iOS 27.1+ SDK documentation and Web CSS Viewport Segments / `env(viewport-segment-*)` standards once verified.
- Add representative dual-pane / single-pane transition fixtures strictly in the Web diagnostic harness (`apps/wawona-exact3/tests/`).
- Keep shared Contract layout responsive to real viewport width/height and host-provided insets without UA sniffing or duplicating Apple native SwiftUI/UIKit code owned by Astra.
