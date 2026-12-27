#!/bin/bash
# Run from Exact #9's test revision. Probe only, no product minimum changes.
set -euo pipefail
[[ $(git rev-parse HEAD) == 93020e56fa92c815e833042b2a0d936bb9ef7b74 ]]
out=${1:?fresh directory}
version=${2:?deployment floor to probe}
mkdir "$out"
result=0
for sdk in iphonesimulator iphoneos; do
  suffix=
  if [[ "$sdk" == iphonesimulator ]]; then suffix=-simulator; fi
  for mode in hidden base status; do
    flags=(-D NAVIGATION -D NAV_CHROME -D ACCESSIBILITY)
    case "$mode" in
      hidden) flags+=(-D ACCESSIBILITY_HIDDEN) ;;
      status) flags+=(-D STATUS_ANNOUNCEMENTS -D STATUS_OBSERVATION) ;;
    esac
    file="$out/$sdk-$mode"
    rc=0
    xcrun --sdk "$sdk" swiftc -parse-as-library -swift-version 5 -j 1 -whole-module-optimization \
      -module-cache-path "$out/modules" -target "arm64-apple-ios$version$suffix" -sdk "$(xcrun --sdk "$sdk" --show-sdk-path)" \
      "${flags[@]}" apple/swift/{ApplierApply,Chrome,ChromeReadout,Accessibility,ChromeBadge,NoTestIdentifiers}.swift \
      apple/tool/tests/navigation/ReadoutApplierProbe.swift -o "$file" > "$file.log" 2>&1 || rc=$?
    echo "$sdk $mode $version exit $rc"
    if [[ $rc == 0 ]]; then
      shasum -a 256 "$file" |cut -d' ' -f1
      xcrun vtool -show-build "$file"|grep -E 'platform|minos|sdk'
    else
      result=$rc
      grep -E '^apple/.*error:' "$file.log" || tail -10 "$file.log"
    fi
  done
done
exit "$result"
