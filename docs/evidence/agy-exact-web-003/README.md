# AGY-EXACT-WEB-003 Evidence Receipt

Preserves all prior AGY-001 and AGY-002 evidence untouched under `docs/evidence/agy-exact-web-001/` and `docs/evidence/agy-exact-web-002/`.

## Pinned Inputs

- Exact candidate branch: `agy/web-host-visual-001` at `2c943748b0e93f6d43c45808e1889467e1958c6c` (previous: `e878877a0efa9b9ca941c08b35d93d1fce1f4717`, `620ae0937d985a4ed609658b4cbe89327a4d20a7`, initial pin `13178fcff733902ccf4bd3416292cd1146cd0ffa`)
- Wawona candidate branch: `agy/exact-web-visual-001` (parent: `b8d18b5436b771e5259faba1fc581fb5e89fc018`)
- `exact3-integration.toml` updated to `2c943748b0e93f6d43c45808e1889467e1958c6c`.
- Browser: HeadlessChrome/160.0.8195.19 (`chrome-headless-shell-mac-arm64`), served via `exact/web/serve/serve.mjs`
- Viewports (DPR 2): phone portrait `390x844` (light/dark), phone landscape `844x390` (light/dark), tablet `768x1024` (light/dark), desktop `1280x800` (light/dark)

## P0 Fixes

1. **Search Quality (`apps/wawona-exact3/app.ts` and `apps/wawona-exact3/data/src/fuzzy.rs`)**:
   - Replaced cross-field concatenated `fzfScore` with per-field weighted scoring (`name` 400, `tag` 260, `subtitle` 200, `kind` 120, `scope` 120, `summary` 60): exact (`+1000`), word prefix (`+500`), substring (`+250`), and tight single-word subsequence (`gap <= 2`, `name`/`tag` only, capped below substring).
   - Added unit tests in `apps/wawona-exact3/tests/search-scoring.test.ts` (TDD red: 2 pass / 4 fail before fix; green: 6 pass / 0 fail after fix) covering `Lab`, mixed case `lAb`, nonsense zero results, tag/subtitle/notes/fuzzy abbreviation (`dsk`), exact/word/substring/fuzzy ranking, and >32 rows (40 profiles).
   - Added matching unit tests in `apps/wawona-exact3/data/src/fuzzy.rs` (not compiled standalone in this worktree because `data/Cargo.toml` resolves `exact-data-seam` relative to `exact`).
2. **Strict Mandatory Browser Audit (`apps/wawona-exact3/tests/web-visual-audit.mjs`)**:
   - Replaced silent optional clicks with `assert.*` and `mustClick` (nonzero exit on failure).
   - Fixed Settings testIds from wrong `settings-nav-display` to real `settings-section-{display,input,bridge,tags}`.
   - Result: `{"ok":true,"passedChecks":22,"consoleErrors":0,"pageErrors":0}`.
   - Verified:
     - All 8 viewports: `hOverflow: false`, `unnamedVisibleButtons: 0`, `addLeftOfSettings: true`, `selectsCount: 0`, `firstRow.visibleInViewport: true`, `add.bg: "rgb(0, 117, 255)"`.
     - Real keyboard search `"Lab"` -> `["wwn.machines.row.lab"]` (1 row only; inspector switches to `Lab box`).
     - Real keyboard search `"zzzznotfound"` -> `[]` (0 rows + `"No matching machines"` + `"Clear filters"`).
     - Clear search -> all 4 rows restored.
     - `scope-pinned` -> `["wwn.machines.row.apple-container", "wwn.machines.row.desk"]` (`aria-checked="true"`).
     - Grouped popover menu (`2` `<hr>` separators, `10` menuitemradio items, Escape dismisses, `844x390` landscape fits cleanly with zero clipping).
     - `Add -> Cancel` and `Edit -> Cancel` flows.
     - Phone Settings header spans full `390px`, real navigation and Back verified for `Display` (`/settings/display`), `Input` (`/settings/input`), `Bridge` (`/settings/bridge`), and `Tags` (`/settings/tags`), plus `Done`.

## P1 Craft Fixes

- `exact/web/src/output.rs`:
  - `@media (pointer:fine)`: compact `28px` segmented buttons, `32px` menu trigger button, and `32px` primary `Add` button on desktop pointer while preserving `>= 44px` touch targets on coarse input.
  - `[popover][role=menu]`: checkmark gutter with accent checkmarks (`aria-checked=true`), subtle neutral active row tint (no giant blue slabs), `<hr>` separators (added in `apps/wawona-exact3/app.contract`), and `max-height:min(70vh,calc(100vh - 160px));overflow-y:auto` for landscape scrolling.
  - `@media (forced-colors:active)`: high-contrast `Highlight` outlines for active/primary controls.

## Built Artifact SHA256 (`web-v4`)

- `web-v4/index.html`: `2b2f7164839ebed7906466148426c85afe41a870964025acaf16afc863dd9715`
- `web-v4/settings/index.html`: `6031c6fcd61ce1f088cb4739e55bd85dc388f08173c8c80f8ea57ef9ff776172`
- `web-v4/add/index.html`: `314dc5fde9882260ebfbf733af17ffc5d0d0b767d4e30a15026a42abf35b7cc2`

## Unverified / Blockers

- `apps/wawona-exact3/data/src/fuzzy.rs` Rust unit tests were not executed in this isolated worktree because `apps/wawona-exact3/Cargo.toml` resolves `exact-data-seam` at `../../data/seam`.
- `exact/web/tests/nodes-chrome.json` was not hand-edited; `buttonStyle` remains `Inert` until the online `EXACT_NODES_RECORD=1` recorder runs with `brotli`.
- `cargo test --locked --offline -p exact-static-web --lib` remains blocked offline by uncached dev-dependency `brotli v9.1.5`.
- Live Wayland compositor streaming (`local/wawona-present` WebSocket) untouched and untested.
