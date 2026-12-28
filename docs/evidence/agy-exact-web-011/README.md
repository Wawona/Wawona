# AGY-EXACT-WEB-011 Evidence Receipt

Watch-first responsive Web viewport layout (`<= 280 CSS px`). Does not claim physical watch hardware; native Wear OS, watchOS, and AsteroidOS remain owned by their respective lanes. Preserves all prior AGY-001 through AGY-010 receipts untouched.

## Pinned Inputs

- Exact candidate branch: `agy/web-host-visual-001` at `6869fef4fd6df47662fc0a1e8ae98c451e28387f` (no Rust rebuild)
- Wawona candidate branch: `agy/exact-web-visual-001` (parent: `fbb1f729e7ca79f0f941afbbfc2c278f06ee58d0`)

## Watch-First Architecture (`isUltraCompact = page.platform == "web" && viewport.width <= 280`)

- **Removed persistent bottom tab bar** on `<= 280px` (`hasBottomBar: false`), recovering the entire bottom ~64px.
- **Slim single-row header** (`Machines` + `Search` `28x28` + blue `+` `28x28` + `Settings` gear `28x28`): first machine moved from **`y: 207` (v11) -> `y: 103` (v12) -> `y: 61` (v13)** (`+146px` gained).
- **Compact full-bleed rows**: removed redundant subtitle, trailing outline dot, chevron, and group headers on `<= 280px`; tightened list padding (`2px 4px 12px`) and row height (`38px`).
  - `192x192`: **both `Apple Container` and `Desktop Linux` fit completely untruncated**.
  - `240x280`: **all 4 machines (`Apple Container`, `Desktop Linux`, `Lab box`, `Travel laptop`) fit completely untruncated**.
  - `184x224`: `Desktop Linux` and `Lab box` fit completely (`Apple...` truncates slightly due to 184px width).
- **Expandable inline search bar**: renders directly under the slim header when `searchOpen` is active (no bottom bar needed).
- **Watch Settings**: slim `< Settings` back header (`watch-settings-back`) + `Display`, `Input`, `Graphics`, and top of `Env Vars` immediately visible on `240x240`.
- `320px+` Web and all native Apple/Android/Windows/Linux paths remain untouched.

## Verification

- `exact check web apps/wawona-exact3/app.contract --json`: exit 0, 0 errors.
- `exact check ios apps/wawona-exact3/app.contract --json`: exit 0, 0 errors.
- `exact check macos apps/wawona-exact3/app.contract --json`: exit 0, 0 errors.
- `exact --static-web build apps/wawona-exact3`: exit 0.
- `bun apps/wawona-exact3/tests/web-visual-audit.mjs`: exit 0, **29/29 checks passed**, `consoleErrors: 0`, `pageErrors: 0`.
- `bun /tmp/wawona-web-watch-audit.vvmZhF/watch-audit.mjs`: exit 0 across all 6 watch viewports (`184x224`, `192x192`, `227x227`, `240x240`, `240x280`, `flat-tire-240x240`): `hOverflow: false`, `firstRow.y: 61`, `firstRow.h: 38`, `hasBottomBar: false`.
- `bun /tmp/wawona-web-watch-audit.vvmZhF/shape-audit.mjs`: exit 0, generated **distinct visually masked PNGs** (`masked-round-192-*`, `masked-round-227-*`, `masked-flat-tire-240-*`, `masked-rounded-184x224-*`).

## Built Artifact SHA256 (`web-v13`)

- `web-v13/index.html`: `abe06186ddff03695cee2b8732cc1dcfa21f799ce1b4dfca99f30782c232e8e3`
- `web-v13/settings/index.html`: `ff6052086826b2be0346a7897ff0df8a48ab2c02cf542c22180bad6c0f7e16bd`
- `web-v13/add/index.html`: `e84b76a64fffefccab4c8ed761b92e89fb9f14660ff6e3c222552b463c34c4ea`

## Explicit Honest Gaps

- `masked-round-227-machines.png`: under a circular bezel mask, the top-left `Machines` text and top-right `Gear` corner clip outside the circle (standard browsers do not expose physical round watch bezels; native watch hosts own bezel safe-area insets).
- `watch-rect-184x224-machines.png`: `Apple Container` truncates to `Apple...` at 184px width (`Desktop Linux` and `Lab box` fit untruncated).
- `All | Pinned` filter/sort menu omitted on `<= 280px` Machines to keep the single-row header slim; search remains accessible via the header Search icon.
- `exact/web/tests/nodes-chrome.json` remains unedited until online `EXACT_NODES_RECORD=1` with `brotli`; `cargo test --offline -p exact-static-web --lib` blocked by uncached `brotli v9.1.5`; live Wayland stream untouched/untested.
