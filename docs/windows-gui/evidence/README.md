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

## Baseline

Built from Exact `8680cd85` with `bun host/windows/build.mjs wawona --out C:\tmp\wawona-gui-baseline` (exit 0). Painter in that commit is CPU.

| File | Window | What it shows |
| --- | --- | --- |
| `00-baseline-machines.png` | 1024x728 | Empty catalog. Text Sidebar button. Tags have no chevron. |
| `00-baseline-default-store.png` | 1024x728 | Same empty catalog after copying the fixture to `%LOCALAPPDATA%\Wawona\exact-machines-v1.json`. Runtime did not show the file. |
| `00-baseline-740.png` | 740x540 | Split still shown. Detail prompt wraps. |

Baseline cold launch to window: 103, 66, 66 ms. Idle CPU delta over 5 s, three runs: 0. Working set: 43.5 MB.

## After

After captures are added once the changed Exact build is launched.
