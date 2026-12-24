# Native Windows Settings checkpoint

Exact commits `1a13b6ace` through `066c45e31` on `cursor/windows-exact-ui-machines`.

This note records what the Windows host did. It is not a completion claim for native Settings chrome.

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

Windows Settings now uses a two-pane layout at 1024 and at 740. The left pane is a `SysTreeView32` named Settings. The right pane is the selected section. The selected row is highlighted. Segoe MDL2 Assets glyphs mark the sections.

Display shows a native `BUTTON` checkbox for Force Server-Side Decorations and a native `COMBOBOX` for Display Backend. Both bind the contract view id and write the typed value. The painted checkbox and select stay in the contract tree at the same place. The native checkbox is wide enough to cover the painted control. Input and Graphics hide those two native controls.

When section content is taller than the pane, a native `SCROLLBAR` appears on the right of the content. Line down moved the Input form. At 740x540 the Input form fit, and no content scrollbar was shown. At 740x360 the section tree also showed its own native scrollbar.

Tab moves focus from the section tree to the checkbox, then the combo, then back to the tree. Down on the focused tree selected Input. Escape closed Settings and returned to Machines.

Done stays available. The Machines sidebar after Escape still shows two-line rows, icons, and tag dots.

Other Display, Input, and Graphics controls are still the painted contract controls. Toolbar buttons, notes, sliders, and session tabs were not changed in this checkpoint.

## Selection and edits

A click on Input selected Input and hid the Display checkbox and combo. A click on Graphics selected Graphics. Down from Display also selected Input.

A click on the Display checkbox checked it. A second click cleared it. UI Automation Toggle moved the same control from Off to On and back to Off.

The combo was set to Wayland. UI Automation Expand listed Auto, Wayland, and DRM, and SelectionItem set the value to Wayland. The ExpandCollapse state reported by that client was LeafNode, and Collapse then failed.

`compositorBackend` is a persisted contract state. After Wayland was selected, `WM_CLOSE`, and a relaunch, Display Backend was Auto again. That relaunch was tried once with the default development store and once with `EXACT_STORE=real`. This note does not claim that the Windows development build restored the choice.

## Theme

Light and dark captures were taken at 1024x728 and 740x540. Dark uses the dark tree and form colors. The native checkbox and combo on this Server 2022 session stayed light in the dark captures.

High contrast was turned on for one capture and then restored. The form used the system high-contrast colors, including the cyan selection and the system checkbox and combo.

## Accessibility

The UI Automation client result is in `09-uia-1024.md`. Named section buttons, the Display checkbox Toggle pattern, and the Display Backend combo came from the window subtree. The native tree, checkbox, and combo handles still report Pane with zero children.

## Captures

| File | Window | What it shows |
| --- | --- | --- |
| `09-display-1024.png` | 1024x728 | Display selected, native checkbox and Auto combo. |
| `09-display-740.png` | 740x540 | Same two-pane Display layout at the narrow width. |
| `09-input-1024.png` | 1024x728 | Input selected. Display controls hidden. |
| `09-input-740.png` | 740x540 | Input at the narrow width. |
| `09-graphics-1024.png` | 1024x728 | Graphics selected. |
| `09-toggle-on.png` | 1024x728 | Force Server-Side Decorations checked. |
| `09-combo-wayland.png` | 1024x728 | Display Backend set to Wayland. |
| `09-dark-1024.png` | 1024x728 | Dark Display. |
| `09-dark-740.png` | 740x540 | Dark Display at the narrow width. |
| `09-hc-1024.png` | 1024x728 | High contrast Display. |
| `09-input-overflow-740.png` | 740x360 | Input overflow with the native content scrollbar. |
| `09-input-scrolled-740.png` | 740x360 | Input after native line down. |
| `09-key-down-1024.png` | 1024x728 | Down selected Input. |
| `09-tab-1024.png` | 1024x728 | Tab focus on the Display checkbox. |
| `09-persist-relaunch.png` | 1024x728 | After relaunch, Display Backend is Auto. |
| `09-machines-after-settings.png` | 1024x728 | Escape returned to the Machines sidebar. |
| `09-uia-1024.md` | | UI Automation dump. |
