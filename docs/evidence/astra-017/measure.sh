#!/bin/bash
# Launch only on a dedicated simulator and verify the product PID before attaching.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd -P)
out=${1:?new output directory}
udid=${2:?dedicated simulator UDID}
mode=${3:?fit or bounds}
case "$mode" in
  fit) probe=label ;;
  bounds) probe=bounds ;;
  *) exit 2 ;;
esac
app=$(xcrun simctl get_app_container "$udid" com.aspauldingcode.wawona.exact app)
test ! -e "$out"
bash "$here/$mode.sh" "$out" "$udid" &
runner=$!
for ((i=0;i<300;i++));do
  if [[ -s "$out/$mode.png" ]];then break;fi
  if [[ -f "$out/exit" ]];then wait "$runner";exit 1;fi
  sleep 1
done
test -s "$out/$mode.png"
pid=$(sed -n '1s/.*pid: \([0-9]*\),.*/\1/p' "$out/$mode.txt")
ps -p "$pid" -o command= | grep -F "$app/Wawona" >/dev/null
rc=0
xcrun lldb -b -p "$pid" -s "$here/$probe.lldb" >"$out/probe.log" 2>&1 || rc=$?
touch "$out/done"
wait "$runner"
if ((rc));then exit "$rc";fi
grep -E '^(font=|center=|samples=|point=)' "$out/probe.log"
if [[ "$mode" == bounds ]];then
  grep -Fq 'point={419, 112}' "$out/probe.log"
  grep -Fq 'point={492, 112}' "$out/probe.log"
  grep -Fq 'point={196, 356}' "$out/probe.log"
  test "$(grep -c '^samples=' "$out/probe.log")" = 3
else
  grep -q '^font=' "$out/probe.log"
fi
