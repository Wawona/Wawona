# AGY-EXACT-WEB-009 Evidence Receipt

Preserves all prior AGY-001 through AGY-008 evidence untouched.

## Pinned Inputs

- Exact candidate branch: `agy/web-host-visual-001` at `6869fef4fd6df47662fc0a1e8ae98c451e28387f` (no Rust rebuild needed)
- Wawona candidate branch: `agy/exact-web-visual-001` (parent: `c7d7957530434f19104dfcbf7afce2133735988a`)
- Browser: HeadlessChrome/160.0.8195.19 (`chrome-headless-shell-mac-arm64`), served via `exact/web/serve/serve.mjs`

## Fix (`apps/wawona-exact3/app.contract`)

- Added `web: bool` prop to `CatalogControls` (passed `web=(page.platform == "web")` at both call sites, leaving Apple/Android/Windows/Linux untouched).
- On Web, changed `row role="radiogroup"` from `flex=1` (full-width gray slab) to `flex-grow=0 flex-shrink=0 width="auto" min-height=0` with content-sized `All` (`min-width=52`) and `Pinned` (`min-width=64`) buttons, `justify-content="space-between"` placing the compact segmented group left and the `...` overflow button right.
- Kept `>=44px` touch hit target on coarse pointers (`min-height=44`); fine-pointer desktop/tablet/landscape stays `32px` via existing `@media (pointer:fine)`.

## Measured `All | Pinned` Radiogroup Bounds (`report.json`)

- `phone-320-light` (`320x568`): `x: 16, y: 64, w: 128, h: 50`
- `phone-portrait-light` (`390x844`): `x: 16, y: 64, w: 128, h: 50`
- `phone-portrait-dark` (`390x844`): `x: 16, y: 64, w: 128, h: 50`
- `phone-landscape-light` (`844x390`): `x: 10, y: 44, w: 126, h: 32`
- `phone-landscape-dark` (`844x390`): `x: 10, y: 44, w: 126, h: 32`
- `tablet-light` (`768x1024`): `x: 10, y: 44, w: 126, h: 32`
- `tablet-dark` (`768x1024`): `x: 10, y: 44, w: 126, h: 32`
- `desktop-light` (`1280x800`): `x: 10, y: 44, w: 126, h: 32`
- `desktop-dark` (`1280x800`): `x: 10, y: 44, w: 126, h: 32`

## Verification

- `exact check web apps/wawona-exact3/app.contract --json`: exit 0, 0 errors.
- `exact check ios apps/wawona-exact3/app.contract --json`: exit 0, 0 errors.
- `exact check macos apps/wawona-exact3/app.contract --json`: exit 0, 0 errors.
- `exact --static-web build apps/wawona-exact3`: exit 0.
- `bun apps/wawona-exact3/tests/web-visual-audit.mjs`: exit 0, **29/29 checks passed**, `consoleErrors: 0`, `pageErrors: 0` (including fail-closed `115 <= scopeGroup.w <= 185` on all 9 viewports).

## Built Artifact SHA256 (`web-v11`)

- `web-v11/index.html`: `a9040fd6b320db7b8f7c2d97bc8cb36f4d2e64ea4c800eb9c13155b6da8c1d59`
- `web-v11/settings/index.html`: `486cad165d36105b929401c0bec75cbba55896c5ace1523d283350dd523c2707`
- `web-v11/add/index.html`: `c12d05cebf66fe4a28409d2d736debb5b85d477d0bb0c907f69bef16820eca04`

## Unverified / Deferred

- `exact/web/tests/nodes-chrome.json` remains unedited until online `EXACT_NODES_RECORD=1` runs with `brotli`; `cargo test --offline -p exact-static-web --lib` blocked by uncached `brotli v9.1.5`.
- `data/src/fuzzy.rs` Rust tests not run standalone in this worktree; `exact check windows/linux/android` blockers unchanged; live Wayland stream untouched/untested.
