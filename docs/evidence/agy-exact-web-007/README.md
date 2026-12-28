# AGY-EXACT-WEB-007 Evidence Receipt

Preserves all prior AGY-001 through AGY-006 evidence untouched.

## Pinned Inputs

- Exact candidate branch: `agy/web-host-visual-001` at `6869fef4fd6df47662fc0a1e8ae98c451e28387f` (unchanged)
- Wawona candidate branch: `agy/exact-web-visual-001` (parent: `9203b3e7681071e338d4d21a6f35132a8a08cd25`)
- Browser: HeadlessChrome/160.0.8195.19 (`chrome-headless-shell-mac-arm64`), served via `exact/web/serve/serve.mjs`

## Functional Fix (`apps/wawona-exact3/app.contract`)

- Added pure Contract helpers `settingsMatches(q, label)` and `settingsHasMatch(q, cloudSync, desktop)`.
- Added `query: string` prop to shared `SettingsCatalogList` and passed `query=settingsQuery` at both wide sidebar and compact root call sites.
- Filtered every row in both `native` (wide sidebar) and `else` (compact inset-grouped hub) branches with platform capability gating preserved (`cloudSync`, `desktop`).
- Added honest `"No matching settings"` empty state (`testId="settings-empty-search"`) when no section matches.

## TDD Negative Control Receipt (`neg-control-v7.txt`)

- Ran the strengthened `apps/wawona-exact3/tests/web-visual-audit.mjs` against prior `web-v7` BEFORE the fix: **exit 1** (`AssertionError: settings search "Bridge" must show only bridge row, got [all 10 rows]`).

## Verification After Fix (`web-v8`)

- `exact check web apps/wawona-exact3/app.contract --json`: exit 0, 0 errors.
- `exact check ios apps/wawona-exact3/app.contract --json`: exit 0, 0 errors.
- `exact check macos apps/wawona-exact3/app.contract --json`: exit 0, 0 errors.
- `exact --static-web build apps/wawona-exact3`: exit 0.
- `bun apps/wawona-exact3/tests/web-visual-audit.mjs`: exit 0, **27/27 strict checks passed**, `consoleErrors: 0`, `pageErrors: 0`:
  - `settings:phone-search-and-restore`: typing `"Bridge"` shows **only `["settings-section-bridge"]`**, clicking opens `/settings/bridge` (`heading: "Bridge"`), Back returns to `/settings`, typing `"zzzznotfound"` shows **0 rows** + `settings-empty-search`, closing restores `Settings` tab (`aria-selected="true"`) and **all 10 rows**.
  - `history:back-forward`: verifies `machinesUrl` is not `/settings`, `history.back()` returns to `/settings`, and `history.forward()` returns to `/`.
  - All 9 viewports (`320x568`, `390x844` light/dark touch, `844x390` light/dark, `768x1024` light/dark, `1280x800` light/dark) pass all geometry, contrast, label, and non-overflow assertions.

## Built Artifact SHA256 (`web-v8`)

- `web-v8/index.html`: `d06b7d6984d402bccaf95a191fedcbecd4ecef4e336b12643f6f8cf61be375e9`
- `web-v8/settings/index.html`: `2716a8cd12dcc698099dead3087f9f77169b07587391172411af5d8bb5e85fa0`
- `web-v8/add/index.html`: `48eed6718ff34ce18d6917b7cb1e9ab6ccc17850a5e91f4e0e1b16706116e5ac`

## Unverified / Deferred

- `exact/web/tests/nodes-chrome.json` remains unedited until online `EXACT_NODES_RECORD=1` runs with `brotli`.
- `cargo test --locked --offline -p exact-static-web --lib` blocked offline by uncached `brotli v9.1.5`.
- `data/src/fuzzy.rs` Rust tests not run standalone in this worktree; `exact check windows/linux/android` blockers unchanged; live Wayland stream untouched/untested.
