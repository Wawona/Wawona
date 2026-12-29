#!/bin/bash
set -eu
out=${1:?fresh output path}
mkdir "$out"
out=$(cd "$out" && pwd -P)
cd "${EXACT_ROOT:?pinned checkout required}"
result=0
for target in ios macos android web linux windows tvos; do
  mkdir "$out/$target"
  rc=0
  target/debug/contract build "${2:-apps/wawona/app.contract}" --target "$target" --errors-only --json -o "$out/$target/app.plan" >"$out/$target/diagnostics.json" 2>&1 || rc=$?
  echo "$target exit $rc"
  if [ "$rc" -ne 0 ]; then head -c 380 "$out/$target/diagnostics.json"; echo; result=1; continue; fi
  (cd "$out/$target"; shasum -a 256 app.plan)
done
exit "$result"
