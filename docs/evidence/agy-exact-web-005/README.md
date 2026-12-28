# AGY-EXACT-WEB-005 Evidence Receipt

Preserves all prior AGY-001 through AGY-004 evidence untouched under `docs/evidence/agy-exact-web-00{1,2,3,4}/`.

## Pinned Inputs

- Exact candidate branch: `agy/web-host-visual-001` at `6869fef4fd6df47662fc0a1e8ae98c451e28387f` (previous: `bd7b89114867fe22d7445d9432ca6272eaf932e4`)
- Wawona candidate branch: `agy/exact-web-visual-001` (parent: `be149f8e4ae5386e1282164562e51f3ed1e77aee`)
- `exact3-integration.toml` updated to `6869fef4fd6df47662fc0a1e8ae98c451e28387f`.
- Browser: HeadlessChrome/160.0.8195.19 (`chrome-headless-shell-mac-arm64`), served via `exact/web/serve/serve.mjs`

## Structural Fixes

### Wide Settings (`isWide && page.platform == "web"`)

- Full-height sidebar starts at `y = 0` (`sidebarTop === 0`, `sidebarHeight === 800` on `1280x800` desktop), matching Machines.
- Moved `Settings` section header (`sectionTitle` + `Done`) inside the right-hand detail column directly above the form so no full-width masthead cuts off the sidebar.
- Enabled `native=(page.platform == "macos" || page.platform == "web")` on `SettingsCatalogList` in the wide sidebar so compact rows render with the active section clearly selected (`settings-section-display` has `aria-selected="true"` and blue highlight).
- Added `symbol:search` magnifier pill inside the wide Settings sidebar search bar.

### Portrait Settings (`!isWide && page.platform == "web"`)

- Persisted the bottom primary navigation bar (`nav[aria-label="Primary navigation"]`) on root Settings with `Settings` selected (`aria-selected="true"`) and `Machines` returning to Machines root.
- Removed redundant `Done` button on root Settings; child sections (`/settings/display`, etc.) retain `< Settings` Back.
- Added expandable Settings search pill bound to `settingsQuery` (`bottom-search-open` / `bottom-search-close` clearing `settingsQuery`).

### Web Host CSS (`exact/web/src/output.rs`)

- Added theme-aware `mark` styling (`color-mix(in srgb, AccentColor 22%, transparent)` with `CanvasText`).

## Verification

- `exact check web apps/wawona-exact3/app.contract --json`: exit 0, 0 errors.
- `exact check ios apps/wawona-exact3/app.contract --json`: exit 0, 0 errors.
- `exact check macos apps/wawona-exact3/app.contract --json`: exit 0, 0 errors.
- `exact --static-web build apps/wawona-exact3`: exit 0.
- `bun apps/wawona-exact3/tests/web-visual-audit.mjs`: exit 0, `{"ok":true,"passedChecks":24,"consoleErrors":0,"pageErrors":0}`.
  - New checks verified: `settings:wide-full-height-sidebar` (`sidebarTop: 0`, `sidebarHeight: 800`, `displaySelected: "true"`), `settings:phone-persistent-tabs` (`header.w: 390`, `hasBottomBar: true`, `settingsTabSelected: "true"`, `hasDoneBtn: false`).
  - All prior 23 checks preserved and passing (desktop/tablet/landscape full-height Machines sidebar, portrait bottom bar + expandable search, `"Lab"` only, empty state, clear, `scope-pinned`, popover Escape + landscape fit, `Add`/`Edit`/`Cancel`, phone Settings `Display`/`Input`/`Bridge`/`Tags`/Back, keyboard Tab focus).

## Built Artifact SHA256 (`web-v6`)

- `web-v6/index.html`: `375f2ec7b8ae6340d2f141560e677c494fe874d6fa0e20eb28a42bc6450e9864`
- `web-v6/settings/index.html`: `7e5618f417b56bfbd5781b6ccca4363391116c806be5281fe8f36c382ab7e052`
- `web-v6/add/index.html`: `2d3b73ba629f9806aafc6af05a593417c6dcdebcf88c9f9070dee9d27518db5d`

## Explicit Known Items / Unverified

- `phone-portrait-search-open.png`: `Lab` match highlight still renders yellow because `MatchName` in `app.contract` uses an inline highlight color rather than `<mark>`.
- Desktop Settings `Display` heading appears in both the right-pane toolbar and the grouped section header.
- `exact/web/tests/nodes-chrome.json` remains unedited (`buttonStyle` listed as `Inert`) until online `EXACT_NODES_RECORD=1` runs with `brotli`.
- `cargo test --locked --offline -p exact-static-web --lib` remains blocked offline by uncached dev-dependency `brotli v9.1.5`.
- `data/src/fuzzy.rs` Rust unit tests not executed standalone in this worktree (`exact-data-seam` path).
- `exact check windows/linux/android` blockers remain unchanged from AGY-002.
- Live Wayland compositor stream untouched/untested.
