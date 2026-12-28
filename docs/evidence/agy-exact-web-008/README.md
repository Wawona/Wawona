# AGY-EXACT-WEB-008 Evidence Receipt

Preserves all prior AGY-001 through AGY-007 evidence untouched.

## Pinned Inputs

- Exact candidate branch: `agy/web-host-visual-001` at `6869fef4fd6df47662fc0a1e8ae98c451e28387f` (unchanged)
- Wawona candidate branch: `agy/exact-web-visual-001` (parent: `ec54c7de043bae5ab6b7f5dfb1f7674755b47d76`)
- Browser: HeadlessChrome/160.0.8195.19 (`chrome-headless-shell-mac-arm64`), served via `exact/web/serve/serve.mjs`

## Narrow-Screen Craftsmanship Fix (`apps/wawona-exact3/app.contract`)

- On narrow Web rows (`page.platform == "web" && viewport.width < 420`), omitted the redundant trailing `statusText` label while keeping the crisp status dot, trailing disclosure chevron, and full `statusText` inside the button's `aria-label`.
- Set trailing status row to `flex-shrink=0` so title and subtitle never collapse prematurely.
- Result: on `320x568` AND `390x844`, all 4 machine names (`Apple Container`, `Desktop Linux`, `Lab box`, `Travel laptop`) and all 4 full subtitles render completely untruncated.

## Verification

- `exact check web apps/wawona-exact3/app.contract --json`: exit 0, 0 errors.
- `exact check ios apps/wawona-exact3/app.contract --json`: exit 0, 0 errors.
- `exact check macos apps/wawona-exact3/app.contract --json`: exit 0, 0 errors.
- `exact --static-web build apps/wawona-exact3`: exit 0.
- `bun apps/wawona-exact3/tests/web-visual-audit.mjs`: exit 0, **29/29 strict checks passed**, `consoleErrors: 0`, `pageErrors: 0`:
  - `320px:title-untruncated`: verified `Apple Container` `scrollW <= clientW + 1` at `320x568`.
  - `settings:wide-search-filter`: typing `"Bridge"` in desktop Settings sidebar filters to `["settings-section-bridge"]` only, nonsense shows 0 rows + `settings-empty-search`, clear restores all 10 rows.
  - All 27 prior checks preserved and passing (9 viewports, Machines `"Lab"` only + empty + clear, `scope-pinned`, grouped popover + Escape + landscape fit, `Add`/`Edit`/`Cancel`, wide Settings full-height sidebar, phone persistent tabs + `Display`/`Input`/`Bridge`/`Tags`/Back, phone Settings search filter/open/empty/restore, history back/forward, portrait expandable search).

## Built Artifact SHA256 (`web-v9`)

- `web-v9/index.html`: `764f8d84d4c906852f008abd13225198f895a7f6f73b7d7b93c8ce933a746373`
- `web-v9/settings/index.html`: `52183c56d58ff538af5ee86c25f38713a36660ea196fb46c0c43c4c2484c0b47`
- `web-v9/add/index.html`: `0acd2c7cd414cfafe38d4b67b898fd3ee03cfa536f1a4704459c1cdfd48fed43`

## Unverified / Deferred

- `exact/web/tests/nodes-chrome.json` remains unedited until online `EXACT_NODES_RECORD=1` runs with `brotli`; `cargo test --offline -p exact-static-web --lib` blocked by uncached `brotli v9.1.5`.
- `data/src/fuzzy.rs` Rust tests not run standalone in this worktree; `exact check windows/linux/android` blockers unchanged; live Wayland stream untouched/untested.
- 200% zoom, rotate-during-search, and muted-text color token contrast tuning deferred past this bounded checkpoint.
