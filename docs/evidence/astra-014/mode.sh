#!/bin/bash
set -euo pipefail
base=apps/wawona-exact3/modules/wawona-present/macos
xcrun swiftc -parse "$base/PortPresentation.swift" "$base/Organization.swift"
dir=$(mktemp -d)
trap 'rm -f "$dir/test.swift" "$dir/test"; rmdir "$dir"' EXIT
{
 echo 'import AppKit'
 sed -n '/^func portPresentationMode(/,/^}/p' "$base/PortPresentation.swift"
 cat <<'SWIFT'
for full in [false,true] {
  for pref: NSWindow.UserTabbingPreference in [.manual,.always,.inFullScreen] {
    for mode in ["tab","window","ask"] {
      precondition(portPresentationMode(mode, preference: pref, fullScreen: full) == mode)
    }
    let expected = pref == .manual ? "window" : pref == .always ? "tab" : full ? "tab" : "window"
    precondition(portPresentationMode("auto", preference: pref, fullScreen: full) == expected)
  }
}
print("24 AppKit preference cases passed")
SWIFT
} > "$dir/test.swift"
xcrun swiftc "$dir/test.swift" -o "$dir/test"
"$dir/test"
