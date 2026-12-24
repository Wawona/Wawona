# Windows Settings quality and persistence

Exact commits `7e6fba4a8`, `5bc00a2df`, and `d36d62ff5` on `cursor/windows-exact-ui-machines`.

This note records what the Windows host did. It is not a completion claim for native Settings chrome.

## Host

- OS: Microsoft Windows Server 2022 Datacenter 10.0.20348
- DPI: 96, scale 1
- Display: 1024x768
- Build: `bun host/windows/build.mjs wawona --out C:\tmp\wawona-gui-native`
- Build exit: 0
- Machines fixture: copy of `fixture-round2.json` via `WAWONA_MACHINES_STORE`

This VM cannot prove Windows 11 chrome, 150% DPI, multi-monitor layout, or a DWM backdrop. The window stays opaque.

## Settings

Section labels are the system message font, Segoe UI, at the OS size. At 96 DPI that size is readable. The earlier tiny labels came from drawing the title while the icon font was still selected.

Display uses a native `BUTTON` checkbox for each switch and a native `COMBOBOX` for Display Backend. Each checkbox is named. The painted checkbox and select stay in the layout at opacity 0 and are `aria-hidden`. The Windows section list is also `aria-hidden` because the `SysTreeView32` is the visible list.

User-facing Settings no longer show the implementation notes, including "No Advanced row. Nested compositors and Display Backend live here."

On this Server 2022 host, dark mode leaves the system checkbox and combo light. The host does not paint a fake dark control. High contrast uses the system checkbox and combo.

Input, Graphics, and the other sections still use the painted contract controls. Done and Add were not changed.

## Persistence

Windows previously ran `Wawona` with an empty app id, so the Exact store had nowhere to write. `compositorBackend` is now kept under `LocalAppData\exact\com.aspauldingcode.wawona.exact\kv`.

Display Backend was set to Wayland. After close and relaunch on the copied fixture, the combo showed Wayland and the store still held `"wayland"`.

A stored value of `not-a-backend` restored Auto. Standard error said: `persisted state compositorBackend: the stored value does not fit string: the initial value stands`.

With write denied on the kv directory, the store kept the previous value and standard error named each failed `exact.state` write.

## Selection and keyboard

Lab shell stayed selected after Settings opened and Escape returned to Machines.

Tab moved from the section tree through the five Display checkboxes and the combo, then back to the tree. Down on the tree selected Input.

At 740x360 the Input form showed a native content scrollbar and the section tree showed its own scrollbar.

## Accessibility

UI Automation `FromHandle` on the native Settings windows still reports Pane with no patterns and no children. That is the UI Automation result on this host.

MSAA on the same windows reports the native roles:

- `SysTreeView32`: outline, 9 items, Display selected
- each Display `BUTTON`: check button, with the setting name and checked state
- `COMBOBOX`: combo box, value Wayland after restore, 3 children including Open

## Captures

- `10-relaunch-1024.png`
- `10-display-740.png`
- `10-display-dark-1024.png`
- `10-display-dark-740.png`
- `10-display-hc-1024.png`
- `10-display-hc-740.png`
- `10-input-1024.png`
- `10-overflow-740.png`
- `10-selected-1024.png`
- `10-selection-kept.png`
