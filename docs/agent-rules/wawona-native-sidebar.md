# Native Machines sidebar (one only)

**Law:** every Wawona interface sidebar is **native chrome**. There is
**exactly one** sidebar. Never a Library strip plus a catalog column.

## Product shape

| Role | What |
|---|---|
| Sole sidebar | Machines profile list, or Settings catalog when Settings is open |
| Not a sidebar | Library `tablist` (Machines\|Sessions). Hidden on wide (`display="none"`). Compact phone may use it as **UITabBar** only |
| Not a sidebar | Painted `wawona-settings-sidebar` columns, border strips, fake sourceList ink |

Former "second" sidebar (Machines list / Settings catalog) **is** the first
and only sidebar. The outer Library sourceList is **removed**.

## Required (ALL platforms)

| Host | Sole sidebar API |
|---|---|
| macOS Exact | AppKit `.sourceList` via promote of `appearance="none"` list while root `tablist` is `display="none"` |
| iPadOS / visionOS / tvOS | System split / `NavigationSplitView` sidebar |
| iOS phone | Compact: UITabBar is not a sidebar; Machines are content. Wide iPad-class: native split sidebar |
| Windows | WinUI `NavigationView` (Fluent). Never Aqua-looking paint |
| Android | Material navigation rail / drawer when the OS pattern fits |
| Linux | libadwaita / GTK sidebar patterns |

## Exact Contract

1. Wide: root `tablist` `display="none"` so `SidebarMac` does **not** install
   Library as the window sidebar (and does not stack a navigator strip on the
   catalog list).
2. Wide Machines: flat `list` `appearance="none"` `testId="wawona-machines-list"`
   with row presses that open Present (unsaid list-detail). No
   `navigationSplit="320"` beside a live tablist (freeze).
3. Wide Settings: stack root = Settings catalog `appearance="none"`; section =
   detail. `go`+`open` so catalog is stack root. No painted catalog column.
4. Compact: inset-grouped / cards in content; visible `tablist` → UITabBar only.
5. Sessions: `navigationSplit="none"`. Reach Sessions via toolbar / compact tabs.

## Hard rejects

- Two sidebars (Library sourceList + catalog list, or navigator strip + list)
- Painted fake sidebar inside the content column when a native sidebar API exists
- Settings / Tab Overview as AppKit sidebar rows (toolbar / bar only)
- Claiming a painted `navigationSplit` list column is AppKit `.sourceList`
- One shared sidebar skin across macOS and Windows
- Restoring `wawona-settings-sidebar` border column as product chrome

## Bend

`Job.sole_sidebar`: `LibrarySidebar` and `PaintedSidebar` become
`CatalogSidebar`. Laws: `sole_sidebar_promotes`, `sole_sidebar_stays`,
`painted_becomes_catalog` (update `laws.lock` in the same edit).

## Related

`wawona-exact-contract`, `wawona-ui-five-layers`,
`wawona-platform-native-interaction`, Exact `SidebarMac.swift`.
