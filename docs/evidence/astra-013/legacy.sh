#!/bin/bash
set -euo pipefail
# Use a fresh dedicated iPad simulator with the verified product installed.
here=$(cd "$(dirname "$0")" && pwd -P)
root=$(git rev-parse --show-toplevel)
out=${1:?fresh output path}
udid=${2:?dedicated simulator UDID}
mkdir "$out"
out=$(cd "$out" && pwd -P)
cp -R "$root/Tests/ios-xcuitest" "$out/project"
cat "$here/../astra-012/rotation/runner/setup012.swift" "$here/legacy.swift" >> "$out/project/WawonaProductUITests.swift"
rc=0
TEST_RUNNER_WWN_PROFILE=North TEST_RUNNER_WWN_RUN_DIR="$out" \
    xcodebuild test -project "$out/project/WawonaXCUITest.xcodeproj" \
    -scheme WawonaProductUITests -destination "id=$udid" \
    -only-testing:WawonaProductUITests/CatalogSetup -only-testing:WawonaProductUITests/Sidebar013 \
    -parallel-testing-enabled NO -jobs 1 ONLY_ACTIVE_ARCH=YES \
    -collect-test-diagnostics never -derivedDataPath "${WWN_DERIVED:-$out/dd}" \
    CODE_SIGNING_ALLOWED=YES CODE_SIGN_IDENTITY=- \
    -resultBundlePath "$out/tests.xcresult" >"$out/test.log" 2>&1 || rc=$?
echo "$rc" >"$out/exit"
exit "$rc"
