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

| Screen | Native AppKit Reference | Exact 3 macOS Wawona (`631871873f`) |
| --- | --- | --- |
| Display Settings | `ref_settings_display.png` | `exact3_macos_settings_display.png` |
| Machines | `ref_machines.png` | `exact3_macos_machines.png` |

## Observed Differences

- **Display Settings (`exact3_macos_settings_display.png` vs `ref_settings_display.png`):** Row height, `NSSwitch`, `NSPopUpButton` (`Ask`, `Auto`), grouped separators, and footer descender rendering (`Display Backend chooses how a nested compositor presents.`) match AppKit after the `host/macos/swift/Text.swift` descender fix in Exact PR #2 (`631871873f`).
- **Machines (`exact3_macos_machines.png` vs `ref_machines.png`):** Exact 3 macOS currently lands directly on the `Apple Container` detail screen behind a `< Wawona` back button rather than showing the 2-pane vibrant `NSSplitView` sidebar (`ref_machines.png`). Aligning the launch split view remains an open follow-up (`F09`).
