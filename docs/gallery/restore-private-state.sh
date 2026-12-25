#!/usr/bin/env bash
# Restore latest actual successful state. Do not continue past an orphaned
# review artifact or an expired state-bearing run, even after a failed job.
set -euo pipefail
umask 077
die(){ echo 'private gallery prior state unavailable or unresolved; stop without staging' >&2; exit 1; }
[[ "$#" == 3 ]] || die
repo="$1"; branch="$2"; prior="$3"
[[ "$repo" =~ ^[a-zA-Z0-9_.-]+/[a-zA-Z0-9_.-]+$ && "$branch" =~ ^[a-zA-Z0-9_./-]+$ ]] || die
[[ -d "$prior" && ! -L "$prior" && "$prior" == /* && -z "$(ls -A -- "$prior")" ]] || die
runs=$(gh run list --repo "$repo" --workflow gallery-private.yml --branch "$branch" --status completed --limit 20 --json databaseId,conclusion 2>/dev/null) || die
jq -e 'type=="array" and length<=20 and all(.[]; (.databaseId|type=="number" and floor==. and .>0) and (.conclusion|type=="string"))' <<<"$runs" >/dev/null 2>&1 || die
previous=
while IFS=$'\t' read -r run conclusion; do
  [[ "$run" =~ ^[1-9][0-9]{0,15}$ ]] || die
  artifacts=$(gh api "repos/$repo/actions/runs/$run/artifacts?per_page=100" --jq '.artifacts' 2>/dev/null) || die
  jq -e 'type=="array" and length<100 and all(.[]; (.name|type=="string") and (.expired|type=="boolean"))' <<<"$artifacts" >/dev/null 2>&1 || die
  states=$(jq '[.[]|select(.name=="gallery-private-state")]|length' <<<"$artifacts")
  reviews=$(jq '[.[]|select(.name=="gallery-private-review")]|length' <<<"$artifacts")
  [[ "$states" -le 1 && "$reviews" -le 1 ]] || die
  # An uploaded review with no successfully committed state is an unresolved
  # orphan. Fail every mode so a metadata poll cannot conceal it.
  if [[ "$conclusion" != success || "$states" == 0 ]]; then
    [[ "$states" == 0 && "$reviews" == 0 ]] || die
    continue
  fi
  [[ "$(jq -r '.[] | select(.name=="gallery-private-state") | .expired' <<<"$artifacts")" == false ]] || die
  previous="$run"; break
done < <(jq -r '.[]|[.databaseId,.conclusion]|@tsv' <<<"$runs")
[[ "$previous" =~ ^[1-9][0-9]{0,15}$ ]] || die
gh run download "$previous" --repo "$repo" --name gallery-private-state --dir "$prior" >/dev/null 2>&1 || die
[[ -f "$prior/complete-run.json" && ! -L "$prior/complete-run.json" && -f "$prior/receipts.json" && ! -L "$prior/receipts.json" ]] || die
# IDs are owner-private run numbers only; no source identifiers.
printf '%s\n' "$previous"

