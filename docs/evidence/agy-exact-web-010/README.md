# AGY-EXACT-WEB-010 Evidence Receipt

DOM Web ultra-compact responsive stress test (`<= 280 CSS px`). Does not claim physical watch hardware support; native Wear OS, watchOS, and AsteroidOS remain owned by their respective lanes. Preserves all prior AGY-001 through AGY-009 evidence untouched.

## Pinned Inputs

- Exact candidate branch: `agy/web-host-visual-001` at `6869fef4fd6df47662fc0a1e8ae98c451e28387f` (no Rust rebuild)
- Wawona candidate branch: `agy/exact-web-visual-001` (parent: `ec1fce35f1ea49f43b574d5bd7224e163422a34b`)
- Baseline watch captures: `/tmp/wawona-web-watch-audit.vvmZhF/` (first row `y: 207`, overlapping title/Add and bottom tabs)

## Changes (`apps/wawona-exact3/app.contract`)

- Added `derive isUltraCompact = page.platform == "web" && viewport.width <= 280` (leaves `320px+` and all native Apple/Android/Windows/Linux paths untouched).
- Compacted Machines and Settings headers (`font="-exact-headline"`, `line-clamp=1`, tighter padding) so titles never overlap the `+` Add button.
- Suppressed the redundant subtitle and `CatalogControls` row above the list on `<= 280px` so the first machine moves from **`y: 207` up to `y: 103`** (`+104px` gained).
- Switched both bottom navigation bars (`Machines` and `Settings`) to accessible **icon-only `44x44` targets** (`aria-label="Machines"`, `aria-label="Settings"`, `aria-label="Search machines"` / `"Search settings"`), eliminating all tab/search overlap across `184x224`, `192x192`, `227x227`, `240x240`, and `240x280`.

## Verification

- `exact check web apps/wawona-exact3/app.contract --json`: exit 0, 0 errors.
- `exact check ios apps/wawona-exact3/app.contract --json`: exit 0, 0 errors.
- `exact check macos apps/wawona-exact3/app.contract --json`: exit 0, 0 errors.
- `exact --static-web build apps/wawona-exact3`: exit 0.
- `bun apps/wawona-exact3/tests/web-visual-audit.mjs`: exit 0, **29/29 checks passed**, `consoleErrors: 0`, `pageErrors: 0` (all `320px` through `1280px` checks preserved, `126/128px` compact `All | Pinned` preserved).
- `bun /tmp/wawona-web-watch-audit.vvmZhF/watch-audit.mjs`: exit 0 across all 6 watch viewports (`184x224`, `192x192`, `227x227`, `240x240`, `240x280`, `flat-tire-240x240`): `hOverflow: false`, `firstRow.y: 103`, `firstRow.visibleInViewport: true`, `hasBottomBar: true`, zero overlapping bottom controls.

## Built Artifact SHA256 (`web-v12`)

- `web-v12/index.html`: `28812cdaac4be576e9f6412697361e82f4d996937f0e02504364e43cbe16fe1c`
- `web-v12/settings/index.html`: `16bf42cbce90fcbbad9aebc7c4551fd2e515064bab9f863426f510220334733e`
- `web-v12/add/index.html`: `d888837b16ddbcb88a2d34ff735cb4cd48e5915735b21396cf7a6ea7dcce017c`

## Unverified / Explicit Gaps

- On `<= 280px` Machines, `All | Pinned` and the `...` sort/filter menu are hidden to recover vertical space; full search remains accessible via the bottom Search button, and all machines/Settings sections remain scrollable.
- Round/flat-tire physical watch hardware bezels and safe-area masks are not detected by standard browsers; native watch hosts own bezel-aware insets.
- `exact/web/tests/nodes-chrome.json` remains unedited until online `EXACT_NODES_RECORD=1` with `brotli`; `cargo test --offline -p exact-static-web --lib` blocked by uncached `brotli v9.1.5`; live Wayland stream untouched/untested.
