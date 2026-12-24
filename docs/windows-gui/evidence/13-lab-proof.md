# Windows Machines lab and host proof

Host: Windows Server 2022 Datacenter 10.0.20348, 96 DPI.
Exact lab commit: `bb9b7c7f5`.
Exact host build: `bun host/windows/build.mjs wawona --out C:\tmp\wawona-gui-native`, exit 0.
Lab build: `cargo build --release` in `host/windows/examples/gui-lab`, exit 0.
Fixture: `C:\tmp\wawona-gui-fixture\round2.json`.

## Lab choice

The lab is a standalone Win32 executable. It does not load Exact, Wawona, or a webview.

`SysTreeView32` with custom-drawn rows keeps two-line titles, subtitles, icons, tag marks, chevrons, and selection. A grouped `SysListView32` shows native group headers, but its default rows are one line and do not show subtitles or tag marks. Exact keeps the TreeView.

Server 2022 draws Aero. Segoe MDL2 Assets is present. Segoe Fluent Icons is not. The Windows App SDK runtime is not installed. WinUI 3 NavigationView was not run. There is no Mica or acrylic.

## Captures

| File | Window | What it shows |
| --- | --- | --- |
| `13-lab-1024.png` | Lab 1024 | TreeView sidebar, search, tabs, and detail. |
| `13-lab-740.png` | Lab 740 | Same lab at the narrow width. |
| `13-lab-list-1024.png` | Lab 1024 | Grouped ListView comparison. |
| `13-exact-1024.png` | Exact 1024 | Host after the lab comparison. |
| `13-exact-740.png` | Exact 740 | Host at the narrow width. |
| `13-exact-dark-1024.png` | Exact 1024 | Dark page, dark Notes, light Aero combos. |
| `13-exact-hc-1024.png` | Exact 1024 | High contrast. |

Lab dark and high-contrast captures were not kept. Those lab paints left blank tree areas and unreadable Notes.

## Host changes

Exact now uses the system message font, a gray sidebar, MDL2 chevrons, a search magnifier, icon toolbar buttons, and Connection label/value rows. The duplicate Connection line and the Decorations sentence are gone on Windows. Start stays unavailable.

## Limits

Exact still titles the header Machines. The lab shows Wawona, Ports, and GTK tabs. Dark combo boxes stay on the light Aero style. Start stays unavailable.
