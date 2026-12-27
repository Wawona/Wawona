#!/bin/bash
# Isolate the existing no-chrome extension and probe its availability.
set -euo pipefail
out=${1:?fresh output directory}
mkdir "$out"
sed -n '1,/^#endif/p' apple/swift/ModalPresent.swift >"$out/guard.swift"
grep -q 'var routeBackAction:' "$out/guard.swift"
shasum -a 256 "$out/guard.swift" | cut -d' ' -f1
for sdk in iphonesimulator iphoneos; do
    suffix=
    if [[ $sdk == iphonesimulator ]]; then suffix=-simulator; fi
    for v in 15.0 16.0; do
        rc=0
        xcrun --sdk "$sdk" swiftc -swift-version 5 -D BACK_GUARDS -typecheck -j 1 \
            -target "arm64-apple-ios$v$suffix" -sdk "$(xcrun --sdk "$sdk" --show-sdk-path)" \
            -module-cache-path "$out/modules" "$out/guard.swift" >"$out/$sdk-$v.log" 2>&1 || rc=$?
        echo "$sdk $v BACK_GUARDS without NAV_CHROME exit $rc"
        if [[ $v == 15.0 ]]; then
            [[ $rc == 1 ]]
            grep -F "error: 'backAction' is only available in iOS 16.0" "$out/$sdk-$v.log" |sed -n '1s/^.*error:/error:/p'
        else
            [[ $rc == 0 ]]
        fi
    done
done
