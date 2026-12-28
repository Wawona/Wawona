# AGY-EXACT-WEB-004 Evidence Receipt

Preserves all prior AGY-001, AGY-002, and AGY-003 evidence untouched under `docs/evidence/agy-exact-web-00{1,2,3}/`.

Private reference images under `~/Wawona-agent-coordination/references/apple-search-tabs-AjO0ZG/` were inspected for interaction idiom only and NOT committed.

## Pinned Inputs

- Exact candidate branch: `agy/web-host-visual-001` at `bd7b89114867fe22d7445d9432ca6272eaf932e4` (previous: `2c943748b0e93f6d43c45808e1889467e1958c6c`)
- Wawona candidate branch: `agy/exact-web-visual-001` (parent: `f0d709c4f804706c55429c63f03cb63fcced308f`)
- `exact3-integration.toml` updated to `bd7b89114867fe22d7445d9432ca6272eaf932e4`.
- Browser: HeadlessChrome/160.0.8195.19 (`chrome-headless-shell-mac-arm64`), served via `exact/web/serve/serve.mjs`
- Viewports (DPR 2):
  - Phone portrait `390x844` (light/dark, real CDP touch emulation enabled, `maxTouchPoints: 5`)
  - Phone landscape `844x390` (light/dark)
  - Tablet `768x1024` (light/dark)
  - Desktop `1280x800` (light/dark)

## Structural Changes

### Wide / Tablet / Landscape (`isWide && page.platform == "web"`)

- Full-height sidebar starts at `y = 0` (`sidebarTop === 0`, `sidebarHeight === viewport.height`) on desktop (`1280x800`), tablet (`768x1024`), and landscape (`844x390`).
- Moved the `Wawona` toolbar (`Add` left of `Settings` gear) inside the right-hand detail column above `wide-machine-info` so no full-width masthead cuts off the sidebar.
- Capped desktop inspector reading width at `max-width="720px"` for balanced label/value proximity.
- All 4 machines and `Tags` section fit on `844x390` landscape without scrolling.

### Compact Portrait (`!isWide && page.platform == "web"`)

- Removed redundant `Settings` gear from the Machines top header; kept compact blue `Add` button (`>= 44px` hit target).
- Replaced always-visible top search box with a native Web bottom navigation bar (`nav[aria-label="Primary navigation"]`):
  - Collapsed: rounded pill `role="tablist"` (`Machines` | `Settings`) + detached circular `Search` button (`44x44`).
  - Expanded (`searchOpen`): left circular return button + flexible rounded search input pill (`symbol:search` + focused `input type="search"` + native clear) + right circular close button (`44x44`).
- Styled cleanly in `exact/web/src/output.rs` with `env(safe-area-inset-bottom)` clearance, light/dark system tokens, and zero fake Liquid Glass.

## Verification

- `exact check web apps/wawona-exact3/app.contract --json`: exit 0, 0 errors.
- `exact check ios apps/wawona-exact3/app.contract --json`: exit 0, 0 errors (removed `hr` inside `CatalogControls` popover that triggered a UIKit check error).
- `exact check macos apps/wawona-exact3/app.contract --json`: exit 0, 0 errors.
- `exact --static-web build apps/wawona-exact3`: exit 0.
- `bun apps/wawona-exact3/tests/web-visual-audit.mjs`: exit 0, `{"ok":true,"passedChecks":23,"consoleErrors":0,"pageErrors":0}`.
  - Verified `sidebarTop === 0` and `sidebarHeight === h` on desktop, tablet, and landscape.
  - Verified bottom nav bar present, no duplicate header gear, real touch emulation on `390x844`.
  - Verified portrait expandable Search (`bottom-search-open` -> type `"Lab"` -> `["wwn.machines.row.lab"]` only with match highlight -> `bottom-search-close` restores tabs + all 4 rows).
  - Preserved all AGY-003 checks: desktop `"Lab"` only, `"zzzznotfound"` empty state, clear, `scope-pinned`, grouped popover (10 items, Escape dismiss, landscape fit), `Add -> Cancel`, `Edit -> Cancel`, phone Settings full 390px + `Display` / `Input` / `Bridge` / `Tags` / Back / `Done`, keyboard Tab focus.

## Built Artifact SHA256 (`web-v5`)

- `web-v5/index.html`: `5f7bc1a1d94c6087a40d7ebf468859277da959e4ba50716a1f275d181c4996b7`
- `web-v5/settings/index.html`: `c0f129f159360dd0f9396abf5e40e6df375f1a903dcd6568415563e5190385e5`
- `web-v5/add/index.html`: `ff4f733d95cbd556a2e6c74e9d34a11e72b57b1a7cc6a23e86414fbe3fcf30ae`

## Unverified / Blockers

- `exact/web/tests/nodes-chrome.json` remains unedited (`buttonStyle` listed as `Inert`) until online `EXACT_NODES_RECORD=1` runs with `brotli`.
- `cargo test --locked --offline -p exact-static-web --lib` remains blocked offline by uncached dev-dependency `brotli v9.1.5`.
- `data/src/fuzzy.rs` Rust unit tests not run standalone in this worktree (`exact-data-seam` path).
- Live Wayland compositor stream untouched/untested.
