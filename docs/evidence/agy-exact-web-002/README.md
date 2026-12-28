# AGY-EXACT-WEB-002 Evidence Receipt

Preserves all prior AGY-001 screenshots and receipts untouched under `docs/evidence/agy-exact-web-001/`.

## Pinned Inputs

- Exact candidate branch: `agy/web-host-visual-001` at `e878877a0efa9b9ca941c08b35d93d1fce1f4717` (previous AGY-001 commit: `620ae0937d985a4ed609658b4cbe89327a4d20a7`, original pin: `13178fcff733902ccf4bd3416292cd1146cd0ffa`)
- Wawona candidate branch: `agy/exact-web-visual-001` (parent AGY-001 commit: `c3e9597c86a960c78c522ae42df69cf69d979c11`)
- `exact3-integration.toml` updated to candidate branch `agy/web-host-visual-001` and `e878877a0efa9b9ca941c08b35d93d1fce1f4717`.
- Browser: HeadlessChrome/160.0.8195.19 (`chrome-headless-shell-mac-arm64`), served via `exact/web/serve/serve.mjs`
- Reusable audit runner committed at `apps/wawona-exact3/tests/web-visual-audit.mjs`
- Viewports (DPR 2): phone portrait `390x844` (light/dark), phone landscape `844x390` (light/dark), tablet `768x1024` (light/dark), desktop `1280x800` (light/dark)

## Changes

### Exact (`agy/web-host-visual-001` at `e878877a0e`)

- `web/src/output.rs`: styled `[popover][role=menu]` and `button[role=menuitemradio]` rows with light/dark system tokens, anchored popover menus beneath the sidebar trigger on viewports `>= 700px`, styled `[role=radiogroup]+button[aria-haspopup=menu]` to match segmented controls, and applied `:focus-within` rings to search pill rows (`div:has(>input[type=search])`).

### Wawona (`agy/exact-web-visual-001`, Web-scoped Contract candidate)

- `apps/wawona-exact3/app.contract`:
  - Mobile `/settings` column uses `align-items="stretch"` when `page.platform == "web"` (fixes centered 212px shrink-wrap on 390px phone).
  - `wawona-settings-header` adds `width="100%"`.
  - Both `CatalogControls` call sites pass `compact=(usesAppleTabs || page.platform == "web")`, replacing the wrapping 3-select dropdown stack (`selectsCount: 0`) with `All | Pinned` + one compact accessible `...` filter/sort popover menu (`machine-options`).
  - Both search bars wrap `input type="search"` in a rounded pill row with `image "symbol:search" alt=""` when `page.platform == "web"`.
  - `CatalogControls` compact row uses `gap=6` and `align-items="center"`.
- `apps/wawona-exact3/tests/web-visual-audit.mjs`: reusable headless Chromium CDP visual + interaction runner.
- `exact3-integration.toml`: updated candidate framework pin to `e878877a0efa9b9ca941c08b35d93d1fce1f4717`.

## Multi-Host Contract Checks

- `exact check web apps/wawona-exact3/app.contract --json`: exit 0, 0 errors
- `exact check ios apps/wawona-exact3/app.contract --json`: exit 0, 0 errors
- `exact check macos apps/wawona-exact3/app.contract --json`: exit 0, 0 errors
- `exact check windows apps/wawona-exact3/app.contract --json`: exit 2 (`check` runs on web, ios, macos, android, linux only)
- `exact check linux apps/wawona-exact3/app.contract --json`: exit 1 (pre-existing: Linux module packages cannot yet be combined with an app worker)
- `exact check android apps/wawona-exact3/app.contract --json`: exit 1 (pre-existing: `local/wawona-present` lacks `modules/wawona-present/android/`)

## Verification Summary (`report.json`)

- `exact --static-web build apps/wawona-exact3`: exit 0
- `bun apps/wawona-exact3/tests/web-visual-audit.mjs`: exit 0, `consoleErrors: 0`, `pageErrors: 0`, 8 viewport captures.
- `phone-settings-light.png` & `phone-settings-dark.png`: header `x: 0, w: 390` on `390px` viewport; full-width inset-grouped Settings list.
- `desktop-filter-menu.png`: `filterMenuOpen: true`, 10 menuitemradio items, anchored directly under the sidebar trigger button.
- `desktop-search-lab.png`: real keyboard typing (`Input.insertText("Lab")`) triggered live fuzzy search (section changed from `Machines` to `Results` with match context subtitles and native clear button).
- `scopePinned`: filtered to `["wwn.machines.row.apple-container", "wwn.machines.row.desk"]` with `aria-checked="true"`.
- `addOpen`: `/add` with Cancel button.
- `editOpen`: `/m/apple-container`.
- `keyboardFocus`: `activeTag: "BUTTON"`, `activeTestId: "toolbar-settings"`, `hOverflow: false`, `unnamedVisibleButtons: 0`, `addBg: "rgb(0, 117, 255)"`, `addColor: "rgb(255, 255, 255)"`, `addLeftOfSettings: true`, `selectsCount: 0`, `hasFilterMenuBtn: true`, `firstRow.visibleInViewport: true`.

## Built Artifact SHA256 (`web-v3`)

- `web-v3/index.html`: `195f565e3a7879c15ac09101d96c0974015d9816f40d5da9800d8f0928da82cb`
- `web-v3/settings/index.html`: `a2c3b518bd8045c02c7cf08e3050c00016916c93f04b11591877e5932943fcb2`
- `web-v3/add/index.html`: `4e690fb382904162305ea5d132f2b0823993711a630a6ef5d174f174fd327d97`

## Explicit Failures / Not Verified

- `searchTypeLab` returned all 4 rows in fuzzy search mode (matching `Lab` in the catalog triggered Exact's fuzzy matcher and switched `Machines` -> `Results`, so all 4 rows remained ranked rather than filtered to 1 row).
- `settings-nav-display` selector did not match the Settings row button in the phone Settings screenshot (`phone-settings-display.png` remained on `/settings`).
- `exact/web/tests/nodes-chrome.json` was NOT hand-edited to avoid fabricating browser oracle output; it still lists `buttonStyle` as `Inert` until the online `EXACT_NODES_RECORD=1` recorder is run with `brotli`.
- `cargo test --locked --offline -p exact-static-web --lib` remains blocked offline by uncached dev-dependency `brotli v9.1.5`.
- Live Wayland compositor streaming (`local/wawona-present` WebSocket) untouched and untested.
