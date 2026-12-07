# Exact native controls (no web look-alikes)

Hard rule for Wawona product Machines / Global Settings Exact chrome on every
host. Shared Contract semantics; **native paint and interaction per OS**.

Authority layers: `wawona-exact-forced`, `wawona-platform-native-interaction`,
`wawona-ui-five-layers`, skill `wawona-exact-contract`.

## Principle

Contract declares **roles and structure** (`tablist`, `switch`, `sourceList`,
`navigationSplit`, `listStyle`, `appearance`). Exact **hosts** map those roles
to platform controls. Never paint a cross-platform skin that imitates another OS
or a browser.

## Required native mappings (examples)

| Contract role / pattern | macOS | iOS / iPadOS | Android / others |
|---|---|---|---|
| `input type="checkbox" switch` | `NSSwitch` | `UISwitch` | Material switch |
| Library `role="tablist"` (compact) | System tab bar when promoted | `UITabBar` | Bottom nav / rail per guidelines |
| Primary session / client tabs | Safari-class bar (`UnifiedTabBar` / `NSTabBar`), not `NSButton` strip theming | Page-style tab bar, not faux segmented pills | Material tabs / host idiom |
| Wide sidebar | `NSSourceList` / split promote | `UICollectionView` sidebar / split | Navigation rail + list |
| Settings catalog | Split list-detail promote | Inset grouped list / stack push | Settings-style list |
| `button` in toolbar / header | `NSToolbar` / native bar items | `UIBarButtonItem` | Toolbar / top app bar |
| Settings toggles via `PrefSwitch` | Platform switch at row trailing edge | Same | Same |

Do not re-theme native controls with Contract hex, fake bezels, or web CSS
shapes. Gate: `bun scripts/no-tells.mjs apps/wawona`.

## Hard rejects

- Web-lookalike controls: HTML-style pills, flat fake toggles, drawn tabs that
  are not host `tablist` / primary tab bar adapters
- `NSButton` / `NSButtonCell` strips painted to mimic Safari tabs or iOS
  segmented control when the host already provides a primary tab bar API
- One visual skin shipped on every platform (pixel-parity chrome)
- `WKWebView`, embedded browser, or CSS/Tailwind/React **product** chrome for
  Machines, Settings, or session shell (iframe rows are not product chrome)
- Hand SwiftUI / Compose / AppKit trees **beside** Contract as a second
  Machines/Settings UI
- Painted `wawona-settings-sidebar` or Library tablist + promoted list (double
  sidebar). Rule: `wawona-native-sidebar`
- Inventing React, Tailwind, or hex tells in `app.contract` to fake native look

## Contract author rules

1. Use built-in roles: `switch`, `tablist` + `role="tab"`, `navigationSplit`,
   `listStyle="inset-grouped"`, `appearance="none"` only when promoting into
   host chrome (not to draw a fake sidebar).
2. Components like `PrefSwitch` / `PrefSelect` stay thin: label + native control.
3. Session Wayland surface stays `wayland-present` on the present route only.

## Verify

Per host on a running tip: switches flip with system animation, tabs use host
primary bar, wide Settings uses native split. Exact agent / Appium / agent-device
per `wawona-exact-macos-run` and `wawona-test-tip-app`. Unrun target = gap, not
pass.

## Related

`wawona-exact-forced`, `wawona-platform-native-interaction`,
`wawona-exact-contract`, Exact `docs/control-roles-measured.md`,
`apps/wawona/docs/wawona-native-sidebar.md`.