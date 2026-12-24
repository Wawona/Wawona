# Windows Machines theme proof

Host: Windows Server 2022 Datacenter 10.0.20348, 96 DPI, 1024x768 display.
Exact: `f0a407c24` on `cursor/windows-exact-ui-machines`.
Build: `bun host/windows/build.mjs wawona --out C:\tmp\wawona-gui-native`, exit 0.
Fixture store: `C:\tmp\wawona-gui-fixture\round2.json`. Relaunch kept that store.

## Host theme

Visual styles are active. The executable uses Common Controls 6, and the host draws `Aero.msstyles`. The system message font is Segoe UI. Native fields use that face with a 14 px floor. Segoe MDL2 Assets is installed. Segoe Fluent Icons is not. Add, Edit, Pin, Unpin, and Settings use MDL2 glyphs.

Microsoft documents `DWMWA_USE_IMMERSIVE_DARK_MODE` from Windows 11 build 22000, and `DWMWA_SYSTEMBACKDROP_TYPE` from Windows 11 build 22621. This host is Server 2022 build 20348. The dark title bar did paint after the immersive dark attribute was set. `DWMWA_SYSTEMBACKDROP_TYPE` is not used. There is no Mica or acrylic.

`SetWindowTheme` with `DarkMode_Explorer` did not open button, combo, or edit theme data on this host, so it was not adopted. Dark mode paints the page, title bar, search field, and Notes edit. Push buttons and combo boxes stay on the light Aero visual style.

Windows App SDK 1.6 through 2.0 lists Windows Server 2022 as supported. WinUI 3 is the Windows App SDK native UI. This host does not have the Windows App SDK runtime installed, and the runtime was not installed. The Rust Win32 host stays in place.

References:
- https://learn.microsoft.com/windows/win32/controls/visual-styles-overview
- https://learn.microsoft.com/windows/win32/api/dwmapi/ne-dwmapi-dwmwindowattribute
- https://learn.microsoft.com/windows/win32/controls/wm-ctlcoloredit
- https://learn.microsoft.com/windows/apps/windows-app-sdk/support
- https://learn.microsoft.com/windows/win32/controls/use-tree-view-infotips
- https://learn.microsoft.com/windows/win32/controls/ttm-setmaxtipwidth

## Captures

| File | Window | What it shows |
| --- | --- | --- |
| `12-selected-1024.png` | 1024x728 | Light theme, Lab shell selected. Native Add, Unpin, Edit, disabled session buttons, combos, and Notes. |
| `12-selected-740.png` | 740x640 | Same selection at the narrow width. Detail scrollbar is visible. Notes sit below the fold. |
| `12-scrolled-740.png` | 740x640 | Detail scrolled. Notes and the edited Lab shell text are visible. |
| `12-remote-1024.png` | 1024x728 | Build box selected. Notes read `Fixture SSH notes.` |
| `12-dark-1024.png` | 1024x728 | Dark page, dark title bar, dark Notes. Buttons and combos stay light Aero. |
| `12-dark-740.png` | 740x640 | Dark theme at the narrow width. |
| `12-hc-1024.png` | 1024x728 | High contrast. Buttons and Notes use system borders. |
| `12-input-1024.png` | 1024x728 | Settings Input. Native checkboxes and the Multi-Touch combo. |
| `12-persist-1024.png` | 1024x728 | After relaunch, Lab shell still shows `Lab shell notes edited.` |

## Accessibility and keyboard

MSAA on the visible native children, light and high contrast: Search, Settings, Add, Unpin, Edit, Start unavailable, Focus, Stop, Manage tags, Open in, Decorations, Notes. Start unavailable, Focus, and Stop report unavailable. Combo values were Window and Default for Lab shell.

`System.Windows.Automation` `FromHandle` reports these children as Pane. Button names were Settings, Add, Unpin, Edit, Start unavailable, Focus, Stop, and Manage tags. Combo names from that API were the current values Window and Default. Notes name from that API was the notes text. MSAA is the name source that returned Open in, Decorations, and Notes.

Tab from Notes moved to Add, Unpin, Edit, Manage tags, the two combos, and back to Notes. Disabled Start unavailable, Focus, and Stop were skipped.

## Persistence and selection

Lab shell notes stayed `Lab shell notes edited.` across relaunch. Selecting Build box showed `Fixture SSH notes.` and did not replace the Lab shell notes.

## Limits

The cropped window captures did not include the sidebar infotip, even when the tree tooltip window reported visible. Start stays unavailable. No session adapter. This VM does not show Windows 11 chrome.
