# Exact forced (pure Rust + Exact chrome)

Product policy is Rust (`src/domain` + UniFFI). Product Machines/Settings
chrome must use Wawona's Expo Exact fork (`exact/apps/wawona/app.contract` +
Exact hosts). Not iced/egui/gpui. Not a permanent parallel SwiftUI/Compose UI.

## Agent loop (no Exact MCP)

Expo's public Expo Skills / Expo MCP are for Expo RN / EAS, **not** Exact.
Exact agents use the checkout: `AGENTS.md`, `bun scripts/exact.mjs` (structured
`contract build --json --errors-only`), `scripts/agent.mjs`, plus Wawona
`cargo xtask` and skill `wawona-exact-contract`. Hard reject Expo RN skill
plugins on Exact Contract work (they emit JSX).

Canonical: `Wawona/docs/agent-rules/wawona-exact-forced.md`.
Cursor: `wawona-exact-forced`. Skill: `wawona-exact-contract`.
Dual-run end: Exact-only (`wawona-exact-dual-run` M8).
Dogfood: `cargo app` or `cargo xtask run macos` from `Wawona/`.

Also load `wawona-exact-ui-design` + `frontend-design` / `impeccable` / `better-*` for craft; Contract stays no-tells.

## No double buttons (Machines Add)

Primary Add is header-only (`testId=machine-add`). Hard reject
`machine-add-card` or any in-content dashed second Add Wayland app
control. Contract header comment + skill `wawona-exact-contract` enforce
the same law.

