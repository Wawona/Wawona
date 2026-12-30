#!/bin/bash
set -euo pipefail
# Run from the source root. Supply output path, simulator UDID and wide or compact.
here=$(cd "$(dirname "$0")" && pwd -P)
root=$(git rev-parse --show-toplevel)
out=${1:?fresh output path}
udid=${2:?dedicated simulator UDID}
mkdir "$out"
out=$(cd "$out" && pwd -P)
cp -R "$root/Tests/ios-xcuitest" "$out/project"
cat "$here/portrait.swift" >> "$out/project/WawonaProductUITests.swift"
sed 's/WWN_RUN_DIR"]!)/WWN_RUN_DIR"]!).appendingPathComponent("search")/' "$here/../astra-013/pad.swift" >> "$out/project/WawonaProductUITests.swift"
rc=0
TEST_RUNNER_WWN_PROFILE="portrait" TEST_RUNNER_WWN_RUN_DIR="$out" \
    xcodebuild test -project "$out/project/WawonaXCUITest.xcodeproj" \
    -scheme WawonaProductUITests -destination "id=$udid" \
    -only-testing:WawonaProductUITests/Portrait014 -only-testing:WawonaProductUITests/Sidebar013 \
    -parallel-testing-enabled NO -jobs 1 ONLY_ACTIVE_ARCH=YES \
    -collect-test-diagnostics never -derivedDataPath "${WWN_DERIVED:-$out/dd}" \
    CODE_SIGNING_ALLOWED=YES CODE_SIGN_IDENTITY=- \
    -resultBundlePath "$out/tests.xcresult" >"$out/test.log" 2>&1 || rc=$?
echo "$rc" >"$out/exit"
exit "$rc"
