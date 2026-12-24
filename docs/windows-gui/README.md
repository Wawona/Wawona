# Windows Machines GUI

Native Wawona Machines chrome on Windows is Exact UI 3.x (`apps/wawona` in the sibling Exact checkout), hosted by `wawona-windows`. The compositor host in this repository (`wawona-windows-host`) is a separate workstream.

This VM is Windows Server 2022 (10.0.20348), 1024x768, 96 DPI. Do not read these notes as Windows 11 visual proof. Exact Windows paints the CPU painter. Titlebar and caption buttons are native Win32.

## Launch

Exact branch for this GUI work: `cursor/windows-exact-ui-machines`, based on Exact `platforms/matrix`.

```bat
call "C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat"
cd exact
bun host\windows\build.mjs wawona --out C:\tmp\wawona-gui-after
C:\tmp\wawona-gui-after\Wawona.exe
```

Canonical `cargo xtask build windows` still fails on this Windows host (71 Unix-only errors). Use the Exact Windows bake above.

## Store

Windows starts with an empty machine catalog. Tags default to Work, Personal, and Production.

- Default file: `%LOCALAPPDATA%\Wawona\exact-machines-v1.json`
- Override: `WAWONA_MACHINES_STORE`
- Import if present: `%APPDATA%\wawona\machine-profiles-v1.json` or `%USERPROFILE%\.config\wawona\machine-profiles-v1.json`

Verification used a marked fixture with Native Shell `Lab shell` and SSH `Build box`. That fixture is test data, not a product seed.

## Honest Start

Start, Focus, and Stop do not open a fake client tab on Windows. Start reports that the Windows compositor host is not wired to this Machines window yet. See `compositor-interface.md`.

## Tests

```bat
cd exact\apps\wawona
cargo test -p wawona-data --offline --locked --target x86_64-pc-windows-msvc
```

Acceptance gates: `acceptance-matrix.json`.
