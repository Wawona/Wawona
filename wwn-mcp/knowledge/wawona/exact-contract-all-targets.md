# Exact Contract UI + ALL_TARGETS

## What

Wawona is **pure Rust** for product policy and **forced Exact** for Machines /
Global Settings chrome (Expo Exact fork). Contract file:
`exact/apps/wawona/app.contract`. Exact hosts paint it natively (UIKit, AppKit,
Fluent, web, AsteroidOS, …). Hard reject iced/egui/gpui Machines chrome.
Rule: `wawona-exact-forced`. Product capability gates stay in
`wawona-platform-targets`.

## ALL_TARGETS

Authority: Wawona repo-root `platforms.json`. Aliases: `ALL_TARGETS`,
`APPLE_TARGETS`, `MOBILE_TARGETS`, `DESKTOP_TARGETS`, `WEARABLE_TARGETS`,
`TV_TARGETS`, `WEB_TARGETS`, `EXACT_HOSTS`, `SHARED_CORE`.

When a prompt says `ALL_TARGETS`, agents must read that manifest, touch every
listed target, and report a per-target matrix. Never silent omit. Host machine
availability is not the scope.

## Agent requirements

1. Skill `wawona-exact-contract` before editing the Contract.
2. Exact `llp-orient` when changing Contract structure.
3. `bun scripts/no-tells.mjs apps/wawona` must stay clean (shelf bar).
4. Portable `symbol:` roles only for ALL_TARGETS chrome (no `symbol:sf/`).
5. Compact: `appearance="auto"` inset-grouped. Wide (`viewport.width >= 700`):
   `appearance="none"` + `navigationSplit` for Mac sourceList.

## #67

Issue Wawona/Wawona#67 (cross-platform UI contracts): Exact Contract replaces
YAML UI codegen for chrome; Rust UniFFI owns validation/schema. Close only when
Exact hosts + UniFFI wire are green. Map:
`exact/apps/wawona/docs/issue-67-exact-path.md`.

## Related skills / rules

- `wawona-exact-contract`, `wawona-all-targets`, `wawona-platform-targets`
- Exact: `llp-orient`, `llp-create`, `exact-panel`, `exact-orchestrate`
- Oracle: Exact `apps/shelf/app.contract`, `docs/start-here.md`
