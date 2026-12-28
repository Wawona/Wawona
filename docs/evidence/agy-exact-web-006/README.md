# AGY-EXACT-WEB-006 Evidence Receipt

Preserves all prior AGY-001 through AGY-005 evidence untouched.

## Pinned Inputs

- Exact candidate branch: `agy/web-host-visual-001` at `6869fef4fd6df47662fc0a1e8ae98c451e28387f` (unchanged from AGY-005)
- Wawona candidate branch: `agy/exact-web-visual-001` (parent: `901a2c7922f2efcee8f812ab5c9436059cea6041`)
- Browser: HeadlessChrome/160.0.8195.19 (`chrome-headless-shell-mac-arm64`), served via `exact/web/serve/serve.mjs`

## Changes (`apps/wawona-exact3/app.contract`)

1. Replaced `MatchName` inline `-exact-system-yellow` highlight with theme-aware `-exact-fill` background, bold weight (`700`), and `AccentColor` text.
2. Suppressed duplicate `Display` grouped section header on Web (`text (page.platform == "web" ? "" : "Display")`) on both wide and compact Settings screens (toolbar header already names `Display`).

## Verification

- `exact check web apps/wawona-exact3/app.contract --json`: exit 0, 0 errors.
- `exact check ios apps/wawona-exact3/app.contract --json`: exit 0, 0 errors.
- `exact check macos apps/wawona-exact3/app.contract --json`: exit 0, 0 errors.
- `exact --static-web build apps/wawona-exact3`: exit 0.
- `bun apps/wawona-exact3/tests/web-visual-audit.mjs`: exit 0, `{"ok":true,"passedChecks":27,"consoleErrors":0,"pageErrors":0}`:
  - Viewports (9): `phone-320-light` (`320x568`, `hOverflow: false`, bottom tabs + circular Search fit cleanly), `phone-portrait-light/dark` (`390x844`, touch emulation), `phone-landscape-light/dark` (`844x390`), `tablet-light/dark` (`768x1024`), `desktop-light/dark` (`1280x800`).
  - Search: `search:Lab-only`, `search:empty-state`, `search:cleared`, `portrait:expandable-search`.
  - Scope/Menu: `scope:pinned`, `menu:open-grouped`, `menu:escape-dismiss`, `menu:landscape-fits`.
  - Flows: `flow:add-cancel`, `flow:edit-cancel`.
  - Settings: `settings:wide-full-height-sidebar`, `settings:phone-persistent-tabs`, `settings:section-{display,input,bridge,tags}`, `settings:phone-search-and-restore`.
  - History: `history:back-forward`.

## Built Artifact SHA256 (`web-v7`)

- `web-v7/index.html`: `100f2fca7719daa682e11b3eb35bd04f46da2e7d1803995cc53f8132fd741558`
- `web-v7/settings/index.html`: `40625960584b7fe4244df3d81a7b3dceaf9b567f1c9254badeb6ddfa62540835`
- `web-v7/add/index.html`: `6c1bec523470d06c166cde42f7c3ca83873070644908795a28341f60112d73df`

## Explicit Honest Gaps / Unverified

- `phone-settings-search-open.png`: `settingsQuery` binds `"Bridge"` and close restores the Settings tab, but `SettingsCatalogList` does not yet filter its 10 rows by `settingsQuery`.
- `exact/web/tests/nodes-chrome.json` remains unedited (`buttonStyle` listed as `Inert`) until online `EXACT_NODES_RECORD=1` runs with `brotli`.
- `cargo test --locked --offline -p exact-static-web --lib` blocked offline by uncached dev-dependency `brotli v9.1.5`.
- `data/src/fuzzy.rs` Rust unit tests not run standalone in this worktree (`exact-data-seam` path).
- `exact check windows/linux/android` blockers unchanged; live Wayland stream untouched/untested.
