#!/bin/bash
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd -P)
root=$(git rev-parse --show-toplevel)
out=${1:?fresh path}
udid=${2:?dedicated simulator}
mode=${3:?fixture or rows}
mkdir "$out"
out=$(cd "$out" && pwd -P)
cp -R "$root/Tests/ios-xcuitest" "$out/project"
runner="$out/project/WawonaProductUITests.swift"
flags=()
case "$mode" in
  fixture)
    cat "${EXACT_ROOT:?}/apple/swift/ListRows.swift" "$here/fixture.swift" >>"$runner"
    suite=CellFixture021
    flags+=("SWIFT_ACTIVE_COMPILATION_CONDITIONS=IMAGES ACCESSIBILITY")
    ;;
  rows)
    cat "$here/rows.swift" >>"$runner"
    suite=Rows021
    app=$(xcrun simctl get_app_container "$udid" com.aspauldingcode.wawona.exact app)
    (
      for k in machines settings portrait;do
        until test -s "$out/$k.png";do test ! -f "$out/exit" || exit 1;sleep 1;done
        pid=$(sed -n '1s/.*pid: \([0-9]*\),.*/\1/p' "$out/$k.txt")
        ps -p "$pid" -o command=|grep -F "$app/Wawona" >/dev/null
        xcrun lldb -b -p "$pid" -s "$here/tree.lldb" >"$out/$k.tree" 2>&1
        grep '^row ' "$out/$k.tree" >"$out/$k.rows"
        touch "$out/$k.done"
      done
    )&
    probe=$!
    ;;
  *) exit 2 ;;
esac
rc=0
TEST_RUNNER_WWN_PROFILE=wide TEST_RUNNER_WWN_RUN_DIR="$out" \
xcodebuild test -project "$out/project/WawonaXCUITest.xcodeproj" \
  -scheme WawonaProductUITests -destination "id=$udid" \
  -only-testing:"WawonaProductUITests/$suite" -parallel-testing-enabled NO -jobs 1 \
  ${flags[@]+"${flags[@]}"} ONLY_ACTIVE_ARCH=YES -collect-test-diagnostics never \
  -derivedDataPath "${WWN_DERIVED:-$out/dd}" CODE_SIGNING_ALLOWED=YES CODE_SIGN_IDENTITY=- \
  -resultBundlePath "$out/tests.xcresult" >"$out/test.log" 2>&1 || rc=$?
echo "$rc" >"$out/exit"
if [[ $mode == rows ]];then wait "$probe" || { if [[ $rc == 0 ]];then rc=1;fi; };fi
exit "$rc"
