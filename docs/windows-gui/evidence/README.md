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

Built from Exact `b93ee58ab6c0590658734afad676aa561c61d3bf` with `bun host/windows/build.mjs wawona --out C:\tmp\wawona-gui-003-after` (exit 0). Painter stays CPU. First paint showed the fixture catalog. No extra Add row.

| File | Window | What it shows |
| --- | --- | --- |
| `02-gui003-after-light-local.png` | 1024x728 | Light, Lab shell selected. Group chevrons. All Tags selected. |
| `02-gui003-after-light-remote.png` | 1024x728 | Light, Build box selected. |
| `02-gui003-after-dark-local.png` | 1024x728 | Dark, Lab shell selected. All Tags still has the keyboard focus ring from the prior Tab check. |
| `02-gui003-after-dark-remote.png` | 1024x728 | Dark, Build box selected. |
| `02-gui003-after-search.png` | 1024x728 | Search `Build` filters to Build box and highlights the match. |
| `02-gui003-after-tags-collapsed.png` | 1024x728 | Tags group collapsed. The Tags row has the closed fill. |
| `02-gui003-after-tag-production.png` | 1024x728 | Production filter selected. Only Build box remains. |
| `02-gui003-after-narrow.png` | 740x540 | Narrow split. Sidebar scrollbar visible. Lower tags and notes start clipped. |
| `02-gui003-after-narrow-scrolled.png` | 740x540 | Same narrow window after wheel. Production and Notes are reachable. |
| `02-gui003-after-tab-focus.png` | 1024x728 | Tab moved focus to All Tags. |

Commands and exit codes: contract build 0, no-tells 0, Windows build 0, `cargo test -p wawona-data` 0 with 7 passed. Ctrl+F did not move focus to Search. UIA Invoke on these painted buttons is unsupported; mouse click works. Tag management, session adapter, crash-safe writes, UI Automation, and DPI above 96 stay open.

## GUI-004 layout

Built from Exact `5cbf203bcaf7428f954e3c24657fb4a421dc40f1` with `bun host/windows/build.mjs wawona --out C:\tmp\wawona-gui-004b` (exit 0). Painter stays CPU. Search and Notes borders stay inside the window. No horizontal scrollbar in the 1024 or 740 captures below.

| File | Window | What it shows |
| --- | --- | --- |
| `03-gui004-light-1024-local.png` | 1024x728 | Light, Lab shell selected. Down chevrons, trailing tag dots, Start disabled. |
| `03-gui004-light-1024-remote.png` | 1024x728 | Light, Build box selected. Notes border fully visible. |
| `03-gui004-light-1024-long.png` | 1024x728 | Long machine name stays on one line. Long notes stay inside the field. |
| `03-gui004-light-1024-ctrlf.png` | 1024x728 | Ctrl+F focused Search machines. |
| `03-gui004-light-1024-search.png` | 1024x728 | Search `Build` filters to Build box and shows Build box in the detail pane. |
| `03-gui004-light-1024-arrow.png` | 1024x728 | Down from Lab shell selected Build box. The focus ring is on Build box. |
| `03-gui004-light-1024-arrowleft.png` | 1024x728 | Left collapsed Pinned. Chevron points right. |
| `03-gui004-light-1024-arrowright.png` | 1024x728 | Right expanded Pinned again. |
| `03-gui004-light-1024-collapsed.png` | 1024x728 | Tags collapsed by click. Chevron points right. |
| `03-gui004-light-1024-resized.png` | 1024x728 | After a drag on the divider, the sidebar is wider and the long name shows more characters. |
| `03-gui004-light-740-local.png` | 740x540 | Light narrow, Lab shell selected. Search border visible. |
| `03-gui004-light-740-remote.png` | 740x540 | Light narrow, Build box selected. Lower detail starts below the fold. |
| `03-gui004-light-740-scrolled.png` | 740x540 | Same narrow window after wheel. Notes are reachable and unclipped. |
| `03-gui004-dark-1024-local.png` | 1024x728 | Dark, Lab shell selected. |
| `03-gui004-dark-1024-remote.png` | 1024x728 | Dark, Build box selected. |
| `03-gui004-dark-740-local.png` | 740x540 | Dark narrow, Lab shell selected. |
| `03-gui004-dark-740-remote.png` | 740x540 | Dark narrow, Build box selected. |

Checks: contract build 0, no-tells 0, Windows build 0, `cargo test -p wawona-data` 0 with 7 passed. Ctrl+F focused the Search machines edit. Start unavailable reports enabled=False. Invoke on that button is unsupported. The divider is visible; UI Automation did not expose a Resize sidebar name. Search and Notes remain Exact-painted fields, not Win32 EDIT controls.

## GUI-005 sidebar rows and UI Automation

Built from Exact `9afdac4784f3aa7cfd8098f2436f61bafcbfed93` with `bun host/windows/build.mjs wawona --out C:\tmp\wawona-gui-005b` (exit 0). Visual checkpoint before the host change is Exact `6e6c0eafe7a510457345447c263f76cbd82bffe4`. Painter stays CPU.

Machine rows, tag rows, and group headers are the same width. At 1024 the rows are 244 px. At 740 they are 184 px. Tag dots share the trailing edge. The selected row is a full-width rounded fill. The long name stays on one line in the sidebar and is the full accessible name.

| File | Window | What it shows |
| --- | --- | --- |
| `04-gui005-light-1024-local.png` | 1024x728 | Light, Lab shell selected across the sidebar row. |
| `04-gui005-light-1024-remote.png` | 1024x728 | Light, Build box selected across the sidebar row. |
| `04-gui005-light-1024-long.png` | 1024x728 | Long name ellipsized in the row. Detail title shows the full name. |
| `04-gui005-light-1024-collapsed.png` | 1024x728 | UI Automation Collapse on Machines hid Build box. |
| `04-gui005-light-1024-ctrlf.png` | 1024x728 | Ctrl+F focused Search. |
| `04-gui005-light-1024-split.png` | 1024x728 | Resize sidebar focused. |
| `04-gui005-light-740-local.png` | 740x540 | Light narrow, Lab shell selected. |
| `04-gui005-light-740-remote.png` | 740x540 | Light narrow, Build box selected. |
| `04-gui005-dark-1024-local.png` | 1024x728 | Dark, Lab shell selected. |
| `04-gui005-dark-1024-remote.png` | 1024x728 | Dark, Build box selected. |
| `04-gui005-dark-1024-long.png` | 1024x728 | Dark, long name selected. |
| `04-gui005-dark-740-local.png` | 740x540 | Dark narrow, Lab shell selected. |
| `04-gui005-dark-740-remote.png` | 740x540 | Dark narrow, Build box selected. |
| `04-gui005-uia.md` | | Live UI Automation tree, invocation results, and command exits. |

Live tree: Lab shell, Build box, the long name, All Tags, and the tag rows are ListItem controls with SelectionItem. Selected Lab shell is selected=True. Group headers keep ExpandCollapse. Resize sidebar is a Separator with RangeValue 262.08, minimum 180, maximum 282.24. Right arrow moved that value to 270.08. Left arrow returned it to 262.08. Start unavailable stays enabled=False and has no Invoke pattern. Search machines keeps Value and Text.

`cargo test -p exact-windows --lib uia_selects_invokes_collapses_and_reads_the_splitter -- --ignored` exited 0. That test opens a real window and uses UI Automation to Invoke Save, Select Build, Collapse Machines, and step the splitter with Right arrow.

`cargo check -p exact-painted` exited 0. `cargo test -p exact-painted --lib` did not finish: rustc reported out of memory while compiling the painted test binary.

The 740 remote captures still clip the Open in control and show a horizontal scrollbar in the detail pane, the same as the GUI-004 740 remote capture. Detail title size, thumbnail, and label rows stay for a later round. AutomationId is still empty. This VM still cannot prove Windows 11, 150% DPI, or multi-monitor layout.

## Native search and Settings

Exact `db99cd91e` places a Win32 `EDIT` on the Machines search field and a Win32 `BUTTON` on the Settings control. See `05-native-proof.md`. The 740 detail overflow is still open.

## Search layout and binding

Exact `24b4d97c4` clips the native search field to the sidebar at 740 and 1024, removes the Windows Focus search button, and binds search and Settings by node id. See `06-search-proof.md`. Settings navigation is still stacked above the section controls. The rest of the window is still the neutral painter.

## Native sidebar tree

Exact `553021da1` shows the Windows Machines sidebar in a `SysTreeView32` and binds the selected machine by view id. See `07-sidebar-proof.md`. Tree items are missing from UI Automation on this session. System icons, Settings layout, and the other painted controls are still open.

## Tree paint, expand, and filter

Exact `546b4f45e` paints the native tree with icons, subtitles, tag dots, and group expand glyphs. See `08-sidebar-proof.md` and `08-uia-1024.md`. The native tree handle still reports a Pane with zero children on this session. Settings layout and the other painted controls are still open.

## Native Settings

Exact `066c45e31` shows Windows Settings as a native section tree with a Display checkbox and combo. See `09-settings-proof.md` and `09-uia-1024.md`. The native Settings handles still report Pane with zero children. Display Backend did not survive relaunch on this development build. Other section controls are still painted.
