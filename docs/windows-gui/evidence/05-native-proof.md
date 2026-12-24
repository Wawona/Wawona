# Native Windows search and Settings checkpoint

Exact commit `db99cd91e3a662e01828b17ef153475d5f40cbd4` on `cursor/windows-exact-ui-machines`.

## Host

- OS: Microsoft Windows Server 2022 Datacenter 10.0.20348
- DPI: 96
- Display: one virtual display, captures at 1024x728 and 740x540
- Painter: CPU
- Build: `bun host/windows/build.mjs wawona --out C:\tmp\wawona-gui-native`, exit 0
- Store: copy of `fixture-round2.json` via `WAWONA_MACHINES_STORE`

This VM cannot prove Windows 11 chrome, 150% DPI, or multi-monitor layout. Dark theme was not captured. The session stayed on the light system theme.

## Recovery

GUI-006 and GUI-007 left no pushed commit. After the VM rebuild, those local commits and screenshots were gone. The uncommitted GUI-008 overflow edit was reverted. The 740 detail overflow remains pending.

## Native class proof

Live child windows of the Wawona `Window Class` HWND:

- `Edit`, visible, at 1024 and at 740
- `Button` with text `Settings`, visible, at 1024 and at 740

The packaged `Wawona.exe` embeds `Microsoft.Windows.Common-Controls` version 6.0.0.0. An earlier bake of this branch had no resource section and no common-controls manifest.

Inside the Wawona process, the search `EDIT` font face was Segoe UI. A font handle read from another process is not valid, so the cross-process probe reported `System` and is not the font proof.

Segoe Fluent Icons is not installed here. GDI resolves that face name to Arial. The Settings button draws Segoe MDL2 Assets U+E713.

## Behavior

- Typing `Build` into the native search field filtered the list to Build box. The field showed `Build` and a focus rectangle.
- Clicking the native Settings button opened the Settings page.
- On the Settings page the native Edit and Settings button were hidden.

## Captures

| File | Window | What it shows |
| --- | --- | --- |
| `05-native-1024.png` | 1024x728 | Light Machines. Native search field with cue Search. Native Settings button with the MDL2 gear. |
| `05-native-1024-search.png` | 1024x728 | Native search contains Build. Only Build box remains. |
| `05-native-1024-settings.png` | 1024x728 | Settings page after the native Settings button was clicked. |
| `05-native-740.png` | 740x540 | Same native search field and Settings button at the narrow size. |

The rest of the window is still the painted host. Sidebar rows, other buttons, dropdowns, and the Settings page itself are not native controls in this checkpoint. The 740 detail overflow from earlier rounds is still open.
