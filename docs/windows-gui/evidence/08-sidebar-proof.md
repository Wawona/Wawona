# Native Windows Machines tree paint checkpoint

Exact commits `be1e9dbbd`, `9c2dd64eb`, and `546b4f45e` on `cursor/windows-exact-ui-machines`.

This note records what the Windows host did. It is not a completion claim for native Machines chrome.

## Host

- OS: Microsoft Windows Server 2022 Datacenter 10.0.20348
- DPI: 96
- Display: one virtual display
- Painter: CPU
- Build: `bun host/windows/build.mjs wawona --out C:\tmp\wawona-gui-native`
- Build exit: 0
- Store: copy of `fixture-round2.json`, plus `fixture-many.json` for the long list, via `WAWONA_MACHINES_STORE`

This VM cannot prove Windows 11 chrome, 150% DPI, multi-monitor layout, or a DWM backdrop. The window stays opaque.

## What changed

The sidebar stays a `SysTreeView32`. Custom draw paints group headings, theme expand glyphs, machine icons, a title and subtitle, tag color dots, and a gray selection with a focus rectangle. The long fixture name ends in an ellipsis. Item text keeps the title and subtitle for the accessibility name. Collapsed groups keep their machine rows in the native tree. Left hides the pinned row and leaves Lab shell in the detail pane. Right opens Pinned again and selects Lab shell. All Tags stays the active tag. A search for Build leaves only Build box. Clearing that search selects Lab shell again.

The dark captures use the dark tree background. The many-row capture shows the native tree scrollbar and the clipped long name.

Settings layout, dropdowns, toggles, session tabs, and session actions were not changed in this checkpoint.

## Selection

Home then Down selected Lab shell. The detail pane showed Lab shell, Native Shell, and the fixture notes. Two further Down keys selected Build box. The detail pane showed Build box, `fixture.example.test`, and port 2222.

The same selections were captured at 740x540 and 1024x728. At 740 the detail pane is clipped at the right edge of the window.

## Accessibility

The UI Automation client result is in `08-uia-1024.md`. Named search, Settings Invoke, group ExpandCollapse, and machine ListItems with title and subtitle came from the window subtree. The native tree, Settings button, and search field handles still report Pane. The tree handle still reports zero children.

## Captures

| File | Window | What it shows |
| --- | --- | --- |
| `08-local-1024.png` | 1024x728 | Lab shell selected, two-line row, icon, tag dot. |
| `08-remote-1024.png` | 1024x728 | Build box selected. |
| `08-local-740.png` | 740x540 | Lab shell selected at the narrow split. |
| `08-remote-740.png` | 740x540 | Build box selected at the narrow split. |
| `08-dark-1024.png` | 1024x728 | Dark theme, Lab shell selected. |
| `08-dark-740.png` | 740x540 | Dark theme at the narrow split. |
| `08-collapse-1024.png` | 1024x728 | Pinned collapsed. Lab shell detail remains. |
| `08-expand-1024.png` | 1024x728 | Right opens Pinned and selects Lab shell. |
| `08-filter-1024.png` | 1024x728 | Search Build leaves Build box. |
| `08-filter-clear-1024.png` | 1024x728 | Clearing search selects Lab shell again. |
| `08-many-1024.png` | 1024x728 | Many rows, native scrollbar, long name ellipsis. |
| `08-uia-1024.md` | | UI Automation dump. |
