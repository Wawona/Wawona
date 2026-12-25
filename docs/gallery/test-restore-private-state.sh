#!/usr/bin/env bash
set -euo pipefail
here="$(cd -- "$(dirname -- "$0")" && pwd)"
work="$(mktemp -d)"; trap 'rm -rf -- "$work"' EXIT
mkdir -p "$work/bin" "$work/prior"
export PATH="$work/bin:$PATH" FIXTURE="$work"
cat > "$work/bin/gh" <<'GH'
#!/usr/bin/env bash
set -euo pipefail
if [[ "$1 $2" == "run list" ]]; then cat "$FIXTURE/runs.json"; exit; fi
if [[ "$1" == api ]]; then
  [[ "$2" =~ /runs/([0-9]+)/artifacts ]] || exit 2
  cat "$FIXTURE/artifacts-${BASH_REMATCH[1]}.json"; exit
fi
if [[ "$1 $2" == "run download" ]]; then
  run="$3"; shift 3; while [[ "$#" > 0 ]]; do
    if [[ "$1" == --dir ]]; then dir="$2"; shift 2; else shift; fi
  done
  printf '{}' > "$dir/receipts.json"; printf '{}' > "$dir/complete-run.json"; echo "$run" > "$dir/fixture-run"; exit
fi
exit 2
GH
chmod +x "$work/bin/gh"
cat > "$work/runs.json" <<'JSON'
[{"databaseId":103,"conclusion":"failure"},{"databaseId":102,"conclusion":"success"},{"databaseId":101,"conclusion":"success"}]
JSON
printf '[]\n' > "$work/artifacts-103.json"
printf '[]\n' > "$work/artifacts-102.json"
printf '[{"name":"gallery-private-state","expired":false},{"name":"gallery-private-review","expired":false}]\n' > "$work/artifacts-101.json"
pass=0
reset(){ rm -f "$work/prior/"*; }
expect_fail(){ reset; if bash "$here/restore-private-state.sh" owner/repo main "$work/prior" >/dev/null 2>&1; then echo 'unsafe restoration succeeded' >&2; exit 1; fi; pass=$((pass+1)); }
[[ "$(bash "$here/restore-private-state.sh" owner/repo main "$work/prior")" == 101 ]]
[[ "$(cat "$work/prior/fixture-run")" == 101 ]];pass=$((pass+1))
# Newer failure with a review (or state) is not skipped, even if an older
# successful run is available. No metadata run can hide the orphan.
printf '[{"name":"gallery-private-review","expired":false}]' > "$work/artifacts-103.json"; expect_fail
printf '[{"name":"gallery-private-state","expired":false}]' > "$work/artifacts-103.json"; expect_fail
printf '[]' > "$work/artifacts-103.json"
printf '[{"name":"gallery-private-review","expired":false}]' > "$work/artifacts-102.json"; expect_fail
printf '[{"name":"gallery-private-state","expired":true}]' > "$work/artifacts-102.json"; expect_fail
printf '[{"name":"gallery-private-state","expired":false},{"name":"gallery-private-state","expired":false}]' > "$work/artifacts-102.json"; expect_fail
printf '[{"name":"gallery-private-state","expired":false}]' > "$work/artifacts-102.json"
reset; [[ "$(bash "$here/restore-private-state.sh" owner/repo main "$work/prior")" == 102 ]]; pass=$((pass+1))
echo "$pass restore tests passed (latest state, skipped jobs, orphan failure, expiry, duplicate artifacts)"

