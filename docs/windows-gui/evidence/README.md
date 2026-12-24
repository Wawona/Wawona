# Windows Machines GUI evidence

Cropped window captures from the Exact Windows host. No desktop wallpaper, tokens, or personal paths are in the images.

## Host

- OS: Microsoft Windows Server 2022 Datacenter 10.0.20348
- Display: 1024x768, 96 DPI, one virtual display
- Exact branch: `cursor/windows-exact-ui-machines`
- Exact baseline commit: `8680cd85f975d834c777f3f5616f5a631320d86d`
- Wawona branch: `cursor/wawona-windows-exact-ui-3-x-machines-gui-96d4`
- Capture: `PrintWindow` of the Wawona HWND

This VM cannot prove Windows 11 chrome, 150% DPI, or multi-monitor layout.

## Fixtures

`fixture-round2.json` and `fixture-empty.json` are marked test catalogs. They are not a product seed. Launch with `WAWONA_MACHINES_STORE` pointed at a copy of one of these files. Do not write them over a real user store.

## GUI-002 recovery

At the start of GUI-003 the remote Wawona branch was still `e04ffd58`. A local unpushed commit `abaa20a7` held the empty-catalog baseline shots. Exact HEAD was `8680cd85` with uncommitted GUI-002 edits. Those edits were copied to `C:\tmp\exact-gui-002-wip` and are not this checkpoint.

## Baseline

Built from Exact `8680cd85` with `bun host/windows/build.mjs wawona --out C:\tmp\wawona-gui-baseline` (exit 0). Painter in that commit is CPU.

| File | Window | What it shows |
| --- | --- | --- |
| `00-baseline-machines.png` | 1024x728 | Empty catalog. Text Sidebar button. Tags have no chevron. |
| `00-baseline-default-store.png` | 1024x728 | Same empty catalog after copying the fixture to `%LOCALAPPDATA%\Wawona\exact-machines-v1.json`. Runtime did not show the file. |
| `00-baseline-740.png` | 740x540 | Split still shown. Detail prompt wraps. |
| `01-gui003-light-empty.png` | 1024x728 | GUI-003 first paint of the pinned exe with the fixture store set. Catalog still empty. |
| `01-gui003-add-save-enabled.png` | 1024x728 | Add form after the name field was filled and Tab moved focus. Save check is enabled. |
| `01-gui003-light-local.png` | 1024x728 | Light theme, Lab shell selected. Sidebar and detail visible. |
| `01-gui003-light-remote.png` | 1024x728 | Light theme, Build box selected. |
| `01-gui003-dark-local.png` | 1024x728 | Dark theme, Lab shell selected. |
| `01-gui003-dark-remote.png` | 1024x728 | Dark theme, Build box selected. |
| `01-gui003-narrow.png` | 740x540 | Narrow split. Tags and the bottom of the detail pane clip. No sidebar scrollbar. |

First paint stayed empty even with `WAWONA_MACHINES_STORE` set. Saving one marked Add row refreshed the catalog from the isolated fixture file. The selected shots therefore also show that extra marked row, `Fixture Lab shell`, and the notice `Paired Fixture Lab shell.` The fixture file was restored after capture. Group rows are plain buttons with no chevron and no selected state. The Sidebar control is a text button.

Baseline cold launch to window: 103, 66, 66 ms. Idle CPU delta over 5 s, three runs: 0. Working set: 43.5 MB.

## After

After captures are added once the sidebar change is launched.
