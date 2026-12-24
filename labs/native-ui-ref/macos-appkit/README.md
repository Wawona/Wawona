# macOS AppKit Native Reference Lab

Independent standalone AppKit fixture application used to compare Wawona's Exact 3 macOS host rendering against stock macOS widgets using identical machine and Display Settings strings.

## Reproduce

```sh
export DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer
xcrun swiftc -O -framework AppKit main.swift -o /tmp/native-ref-appkit
/tmp/native-ref-appkit settings-display --out /tmp/ref_settings_display.png
/tmp/native-ref-appkit machines --out /tmp/ref_machines.png
```

## Paired Screenshots

| Screen | Native AppKit Reference | Exact 3 macOS Wawona |
| --- | --- | --- |
| Display Settings | `ref_settings_display.png` | `exact3_macos_settings_display.png` |
| Machines (2-pane split) | `ref_machines.png` | `exact3_macos_machines.png` |

## Observed Comparison

- **Display Settings (`exact3_macos_settings_display.png` vs `ref_settings_display.png`):** Row height, `NSSwitch`, `NSPopUpButton` (`Ask`, `Auto`), grouped separators, and footer descender rendering (`Display Backend chooses how a nested compositor presents.`) match AppKit after `host/macos/swift/Text.swift` in Exact PR #2 (`631871873f353abc675e2cfb777c5581b8ad5524`).
- **Machines 2-pane split (`exact3_macos_machines.png` vs `ref_machines.png`):** Both render the persistent 2-pane layout in Aqua mode on launch with `Wawona` toolbar (Settings gear, Add `+`), `Search machines`, `Pinned` (`Apple Container`, `Desktop Linux`), `Machines` (`Travel laptop`, `Lab box`), `Tags` (`Local`, `Home`, `Work`, `Remote`), and the live `Apple Container` detail inspector (`Local container`, `Unpin`, `Edit...`, `Tags...`, `Connection`, `Session`, `Notes`). Follow-up polish: colored dot fill vs stroke in Exact sidebar tag dots and selected-row accent fill.
