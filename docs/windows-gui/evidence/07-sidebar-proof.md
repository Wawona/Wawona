# Native Windows sidebar tree checkpoint

Exact commits `5f5ac5f16` and `553021da181eebaa9bc52c42ed7599405aea3ff9` on `cursor/windows-exact-ui-machines`.

This note records what the Windows host did. It is not a completion claim for native Machines chrome.

## Host

- OS: Microsoft Windows Server 2022 Datacenter 10.0.20348
- DPI: 96
- Display: one virtual display
- Painter: CPU
- Build: `bun host/windows/build.mjs wawona --out C:\tmp\wawona-gui-native`
- Build exit: 0
- Store: copy of `fixture-round2.json` via `WAWONA_MACHINES_STORE`

This VM cannot prove Windows 11 chrome, 150% DPI, multi-monitor layout, or a DWM backdrop. The window stays opaque.

## What changed

The Windows host places a `SysTreeView32` on the Machines sidebar scrollport. Groups are Pinned, Machines, and Tags. The tree uses Segoe UI, its own selection, and full-row highlight. A machine or tag choice reaches the presenter by the row view id. The painted sidebar list is transparent and hidden from the contract accessibility tree.

Search and Settings keep their native child windows. In the dark capture the search field and the Settings button use dark colors. High contrast was not switched on this VM.

System icons are not on the tree items. Settings is still a stacked list. Detail buttons, dropdowns, and notes are still painted.

## Native windows

At 1024x728 the child windows were:

- `Edit` at 18,79 244x36
- `Button` Settings at 876,32 36x36
- `SysTreeView32` Machines at 18,123 244x589

At 740x540:

- `Edit` at 18,79 170x36
- `Button` Settings at 592,32 36x36
- `SysTreeView32` Machines at 18,123 170x401

The tree item count was 10.

## Selection

Home then Down selected Lab shell. The detail pane showed Lab shell, Native Shell, and the fixture notes. Two further Down keys selected Build box. The detail pane showed Build box, `fixture.example.test`, and port 2222.

The same selections were captured at 740x540 and 1024x728. The long fixture name clips inside the tree width.

Left arrow on the tree collapsed Pinned and hid Lab shell. The detail pane stayed on Lab shell. Right arrow did not expand Pinned again in the following capture.

All rows fit in the tree at these sizes, so a sidebar scrollbar did not appear.

## Accessibility

UI Automation lists the tree window as a Pane named Machines. It does not list the tree items. The painted Pinned, Machines, Tags, and machine buttons are no longer in that tree. Search is an Edit named Search machines, and a Pane still covers the same rectangle. Settings is a Pane named Settings.

Before selection, MSAA reported the tree as role 35 with 10 children. The child names were Pinned, Lab shell, Machines, Build box, the long fixture name, Tags, All Tags, Work, Personal, and Production. After selection, indexed MSAA child reads failed on this session.

## Captures

| File | Window | What it shows |
| --- | --- | --- |
| `07-local-1024.png` | 1024x728 | Lab shell selected in the native tree. |
| `07-remote-1024.png` | 1024x728 | Build box selected in the native tree. |
| `07-local-740.png` | 740x540 | Lab shell selected at the narrow split. |
| `07-remote-740.png` | 740x540 | Build box selected at the narrow split. |
| `07-dark-1024.png` | 1024x728 | Dark theme. Search, Settings, and the tree use dark colors. |
| `07-collapse-1024.png` | 1024x728 | Pinned collapsed. Lab shell detail remains. |
| `07-uia-1024.md` | 1024x728 | UI Automation dump after Lab shell selection. |
