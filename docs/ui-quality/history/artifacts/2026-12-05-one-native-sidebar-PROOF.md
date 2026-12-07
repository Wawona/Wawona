# Proof: one native sidebar (2026-12-05)

## Bake

```text
./target/debug/contract build apps/wawona/app.contract --errors-only
EXIT 0
```

## Exact agent (wide 1100x760)

Tip: `exact/.../com.aspauldingcode.wawona.exact/macos/Wawona.app`

| Check | Result |
|---|---|
| Machines sole list | `wawona-machines-list` + `wwn.machines.row.*` (not grid cards) |
| Settings catalog | `wawona-settings-catalog` + section detail prefs |
| Outer Library Machines\|Sessions | Absent (`wawona-tabs` gone). `wawona-root-tabs` exists for select() |
| Painted `wawona-settings-sidebar` | Absent |
| Screenshots | `sidebar-grade/03-machines-wide.png`, `04-settings-wide.png` |

Compact 420x900 (earlier): cards + inset Settings catalog (not a sidebar). Expected.

## Bend

`sole_sidebar_promotes` / `sole_sidebar_stays` / `painted_becomes_catalog` in `laws.lock`.

## Fail-closed note

Agent tree proves Contract promote targets are live. Claiming AppKit
`.sourceList` paint still needs host SidebarMac confirmation; tree shows
list role + sole catalog, no second Library chrome.
