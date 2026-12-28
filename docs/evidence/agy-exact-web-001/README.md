# AGY-EXACT-WEB-001 Evidence Receipt

## Pinned Inputs

- Wawona worktree: `agy/exact-web-visual-001` at `733ad2a8c107f801b2e834ccedab43e66d33836d`
- Exact worktree: `agy/web-host-visual-001` starting pin `13178fcff733902ccf4bd3416292cd1146cd0ffa`
- Browser: HeadlessChrome/160.0.8195.19 (`chrome-headless-shell-mac-arm64` from local Playwright cache), served via `exact/web/serve/serve.mjs`
- Viewports (DPR 2): phone portrait `390x844` (light/dark), phone landscape `844x390` (light), tablet `768x1024` (light), desktop `1280x800` (light/dark)
- Data: built-in synthetic default catalog (no private personal data)

## Reusable Web Host Fix (`exact`, branch `agy/web-host-visual-001`)

1. `web/src/props.rs`: project `P::ButtonStyle` as `data-exact-button-style` on `<button>` instead of dropping it as `Inert`.
2. `web/src/output.rs`: extend `DOCUMENT_BASE_CSS` for:
   - `button[data-exact-button-style=bordered-prominent]` (`appearance:none!important`, `background:AccentColor`, `color:AccentColorText`, radius `10px`, hover/active/disabled states).
   - `button[data-exact-button-style=bordered]` secondary styling.
   - `[role=radiogroup]:has(>button[role=radio])` native segmented control track + `[aria-checked=true]` elevated pill (preserves authored `min-height=44` touch targets).
   - `select` explicit `color:CanvasText` for dark-mode contrast.
   - Smooth transitions gated by `prefers-reduced-motion:no-preference`.

## Commands and Results

- `cargo build --locked --offline -p exact-cli --bin exact -j 2`: exit 0 (incremental rebuild after edit: 14.25s).
- `exact check web apps/wawona-exact3/app.contract --json`: exit 0, 0 errors (before and after).
- `exact --static-web build apps/wawona-exact3 --out <dir> --json`: exit 0 (before and after).
- Headless browser CDP audit (`before/` and `after/`):
  - `consoleErrors: 0`, `pageErrors: 0`.
  - All 6 viewports: `hOverflow: false`, `addLeftOfSettings: true`, `firstRowVisible: true`, `unnamedVisibleButtons: 0`.
  - `machine-add` button background changed from raw UA gray (`rgb(239, 239, 239)` light / `rgb(107, 107, 107)` dark) to primary blue `rgb(0, 117, 255)` with white icon `rgb(255, 255, 255)`.
  - `All | Pinned` radiogroup changed from indistinguishable raw UA bordered boxes to a native segmented control with clear active pill in light and dark modes.
  - Interactions verified: `scope-pinned` filters to `["wwn.machines.row.apple-container", "wwn.machines.row.desk"]` with `aria-checked="true"`; `machine-add` navigates to `/add`; `toolbar-settings` navigates to `/settings` with sidebar, toolbar, and form.

## Built Artifact SHA256

- `web-before/index.html`: `85ad4c151eafc99657855dfc86fbe32c9d2c6402abe98deae3d17aa5e6c7a2e6`
- `web-after/index.html`: `e82ebbf0ab5e9bf264ec04d0628fb5431aee37b2a6826a459434fb5d871932f2`
- `web-before/settings/index.html`: `7a890834626213f92ed54030a03ec2d02687e6f90d281480bb3f2659b1a0377e`
- `web-after/settings/index.html`: `4b0986cbd4005d3f1002c4ea8cdce4c7f432ce80f7a66ecf1ea66f233c1a5712`

## Shared Contract Defects Left Untouched (for Astra / Coordinated Change)

1. `apps/wawona-exact3/app.contract:2054`: Settings column uses `align-items=(usesAppleTabs && e.name == "settings" ? "stretch" : "center")`. On Web (`usesAppleTabs == false`), the mobile `/settings` header and section list shrink-wrap to 212px centered inside a 390px phone viewport. Proposed minimal correction: use `"stretch"` for `e.name == "settings"` on Web as well (or all platforms).
2. `apps/wawona-exact3/app.contract:3053`: `CatalogControls` uses `flex-wrap="wrap"` with three `<select>` controls (`min-width=88`, `80`, `112`). Inside the 271px desktop/tablet/landscape sidebar, `Ascending` wraps to a full-width second row. Proposed minimal correction: use the compact popover menu (`compact=true`) when sidebar width is constrained, or reduce min-widths/use a compact grid.
3. `apps/wawona-exact3/app.contract:2158-2191`: On narrow Web viewports, rows use `symbol:circle` (outline ring) while the desktop sidebar displays filled colored dots.

## Not Verified / Blockers

- `cargo test --locked --offline -p exact-static-web --lib`: blocked offline by uncached dev-dependency `brotli v9.1.5`.
- `exact/web/tests/nodes-chrome.json`: still lists `buttonStyle` as `Inert`; update when running the online browser oracle (`EXACT_NODES_RECORD=1`).
- Live Wayland compositor streaming (`local/wawona-present` WebSocket): intentionally untouched and untested.
- Search input synthetic `Event('input')` did not trigger live filtering in the headless probe (`searchLab` returned all 4 rows); real keyboard typing should be checked in a follow-up pass.
