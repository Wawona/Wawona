# 2026-12-05: one native sidebar

## Law

Exactly one sidebar. Native on every host. Outer Library sourceList removed.
Former second sidebar (Machines list / Settings catalog) is the sole sidebar.

## Contract (proved bake green)

- Wide root `tablist` `display="none"` (`wawona-tabs`). Compact: UITabBar only.
- Wide Machines: `list appearance="none"` `testId="wawona-machines-list"` +
  `MachineSidebarRow` (host promote).
- Wide Settings: `SettingsCatalogList(..., native=true)`.
- No `wawona-settings-sidebar` painted column.
- `app.json` `modules`: `["wayland-present"]`.
- `bun scripts/no-tells.mjs apps/wawona`: clean.
- `./target/debug/contract build apps/wawona/app.contract`: EXIT 0 (2026-12-05).

## Bend

`Job.sole_sidebar`: Library / Painted → Catalog.
Laws locked: `sole_sidebar_promotes`, `sole_sidebar_stays`,
`painted_becomes_catalog`.

## Rules / skills

- `wawona-native-sidebar` (rule + docs)
- `wawona-ui-five-layers` hard reject double sidebar
- `wawona-exact-contract` skill: one native sidebar ALL platforms

## Fail-closed: native vs Contract-painted

| Surface | Intended | Proved this tip |
|---|---|---|
| Wide Machines list | Host sourceList / NavigationView / rail promote | Contract + bake green. Exact agent tree grade **not** run (host load ≫ cores; concurrent Contract races) |
| Wide Settings catalog | Same promote via `native=true` | Contract + bake green. Agent grade not run |
| Library tablist wide | Hidden (`display="none"`); not a sidebar | Present in Contract |
| Compact tablist | UITabBar only (not a sidebar) | Present in Contract |
| Painted `wawona-settings-sidebar` | Absent | Absent |
| Present hatch | Native `wayland-present` module | Declared + `modules/apple/Present.swift` |

Do not claim live AppKit `.sourceList` paint until Exact agent tree shows sole
Machines/Settings list without Library sourceList chrome.
