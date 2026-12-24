# Search layout and native binding checkpoint

Exact commit `24b4d97c4a9e591eb8f72fd68a15b1bc4127b896` on `cursor/windows-exact-ui-machines`.

This note records what the Windows host did. It is not a completion claim for native Machines chrome.

## Host

- OS: Microsoft Windows Server 2022 Datacenter 10.0.20348
- DPI: 96
- Display: one virtual display
- Painter: CPU
- Build: `bun host/windows/build.mjs wawona --out C:\tmp\wawona-gui-native`
- Build exit: 0
- Store: copy of `fixture-round2.json` via `WAWONA_MACHINES_STORE`

This VM cannot prove Windows 11 chrome, 150% DPI, or multi-monitor layout.

## What changed

The Windows host clips the native search field to the laid-out box and the window. After a resize it paints one more frame, because the first resize frame kept the previous search border. The Windows sidebar no longer shows the separate Focus search button. The painted search field stays in the tree for layout and is transparent. Search edits, focus, and the Settings press reach the presenter by node id.

The rest of the window is still the neutral painter. Settings still shows the section list stacked above the Display controls. Native sidebar, scrollbars, dropdowns, sliders, and toggles are not in this checkpoint.

## Measured search edges

After resize, the dark right edge of the search field was:

- 1024x728: x=261
- 740x540: x=187
- 741x540: x=188

At 740 the sidebar splitter is near x=197. The search field ends before that splitter.

Native child windows at 740x540: `Edit` at 18,79 170x36, `Button` Settings at 592,32 36x36. At 1024x728: `Edit` at 18,79 244x36, Settings at 876,32 36x36.

Collapsing the sidebar hid the `Edit`. Expanding it showed the `Edit` again, and the 740 right edge returned to x=187.

## Input

At 740, typing `Lab` filtered the list to Lab shell. Backspace left `La` and brought Build box and the long name back. Paste of `Build` filtered to Build box. Settings opened from the native button. Close Settings returned to Machines with Build box still selected.

## Detail

Lab shell and Build box were selected at 740x540 and 1024x728. In those captures the Open in and Decorations controls stayed inside the detail pane, and no horizontal scrollbar was visible. At 740 the Notes field sits below the visible area. The earlier 740 Open in clip is not visible in these captures. This note does not treat that as a separate overflow fix.

## UI Automation

Live tree at 1024x728 is in `06-uia-1024.md`. Search machines is an Edit at 18,79 244x36. An unnamed Pane occupies the same rectangle. Settings is a Pane. There is no Focus search button.

## Dark

`AppsUseLightTheme` was set to 0, the window was captured, and the previous value was restored. The dark capture shows the search field inside the sidebar and a visible Settings glyph.

## Files

- `06-search-1024.png`, `06-search-740.png`
- `06-search-740-typed.png`, `06-search-740-backspace.png`, `06-search-740-paste.png`
- `06-search-740-collapsed.png`
- `06-local-740.png`, `06-remote-740.png`, `06-local-1024.png`, `06-remote-1024.png`
- `06-settings-1024.png`, `06-settings-back.png`
- `06-search-1024-dark.png`
- `06-uia-1024.md`
