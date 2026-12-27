#!/bin/bash
# Isolate the exact generated hook from the preserved simulator build directory.
set -euo pipefail
root=${1:?Exact simulator build directory}
out=${2:?fresh directory}
mkdir "$out"
exe="$root/Wawona.app/Wawona"
sha=$(shasum -a 256 "$exe" | cut -d' ' -f1)
[[ "$sha" == f93082400c1cbb75e5d010d749aa9cba1e25bb7a10873a6d2f1ff82d082aa143 ]]
echo "$sha"
xcrun nm -m -u "$exe" | grep -E 'OBJC_CLASS_.*UI(EditMenuInteraction|CalendarView)'
strings "$exe" | grep -E '^(backAction|performWithSender:target:|setBackAction:)$'
echo 'import UIKit' > "$out/hook.swift"
grep '^@MainActor func hasMenuInteraction(' "$root/Links.swift" >> "$out/hook.swift"
shasum -a 256 "$root/Links.swift" "$out/hook.swift" |cut -d' ' -f1
for sdk in iphonesimulator iphoneos; do
  suffix=
  if [[ $sdk == iphonesimulator ]]; then suffix=-simulator; fi
  for v in 15.0 16.0; do
    rc=0
    xcrun --sdk "$sdk" swiftc -typecheck -swift-version 5 -module-cache-path "$out/cache" \
      -sdk "$(xcrun --sdk "$sdk" --show-sdk-path)" -target "arm64-apple-ios$v$suffix" \
      "$out/hook.swift" > "$out/$sdk-$v.log" 2>&1 || rc=$?
    echo "$sdk $v exit $rc"
    if [[ $v == 15.0 ]]; then
      [[ $rc == 1 ]]
      grep -F "error: 'UIEditMenuInteraction' is only available in iOS 16.0" "$out/$sdk-$v.log" | sed -n '1s/^.*error:/error:/p'
    else
      [[ $rc == 0 ]]
    fi
  done
done
