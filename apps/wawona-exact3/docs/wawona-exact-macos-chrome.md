# Wawona Exact macOS chrome law

Authoritative product rules for macOS ExactUI on Wawona (`apps/wawona/app.contract`
+ Apple host paint). Complements `wawona-native-sidebar.md`.

## Session tabs (client sessions)

**Contract**

- One `role="tab"` per open Wayland client (`clientTabEncs`). Library tab text is
  `Machines`. Strip lives in the route **`header`** as `role="tablist"`
  (`testId="wwn.client.tabs"`), not a second painted row under the toolbar.
- Tabs are **text-only**: `button appearance="none" role="tab"`. No symbols inside
  tab buttons. No per-tab close affordance in the tablist (close active session via
  header `session-close-active`; secondary close via tab `contextmenu` →
  `closeClientTab(enc)`).
- Strip is hidden when `clientTabEncs.length == 0`. Gear Settings cover unchanged.

**Host (macOS)**

- **`wwn.client.tabs`:** centred **`NSToolbarItem`** whose view hosts runtime
  **`NSTabBar`** + **`NSTabBarItem`** (`HeaderPrimaryTabsMac.swift`). Safari docs
  name the strip UnifiedTabBar; not `NSToolbarItemGroup` / `NSButtonCell` segments.
- **Other header tablists:** `HeaderSegments` → centred `NSToolbarItemGroup`.
- Selection and actions remain Contract-owned; the host presses authored tabs.

## Switches

- Settings booleans use `PrefSwitch` → `input type="checkbox" switch` → **`NSSwitch`**
  (`SwitchMac` / `ControlKindsMac.swift`). No painted toggle fakes.