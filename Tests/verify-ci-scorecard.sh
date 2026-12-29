#!/usr/bin/env bash
# Execute the actual shared scorecard invoked by both hosted reports.
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
scorecard="$root/scripts/ci/required-scorecard.sh"
scratch="$(mktemp -d)"
trap 'rm -rf "$scratch"' EXIT
export GITHUB_SHA=1234567890123456789012345678901234567890

reset_case() {
  export TIP_RESULT=success TIP_IS_TIP=true TIP_REASON=pull_request
  export NORTH_STAR=success FORMAL=success HEAVY=success C=success SWIFT=success KOTLIN=success NIXFREE=success
  export PRODUCTS=success E2E_IOS=success E2E_ANDROID=success E2E_MACOS=success E2E_LINUX=success
}
assert_case() {
  local mode="$1" expected="$2" detail="$3" exit_code=0
  export GITHUB_STEP_SUMMARY="$scratch/summary"
  : > "$GITHUB_STEP_SUMMARY"
  bash "$scorecard" "$mode" > "$scratch/output" 2>&1 || exit_code=$?
  case "$expected" in
    PASS)
      [[ "$exit_code" == 0 ]] &&
      grep -q '^RESULT: PASS$' "$scratch/output" &&
      grep -Fq '**PASS:**' "$GITHUB_STEP_SUMMARY"
      ;;
    FAIL)
      [[ "$exit_code" == 1 ]] &&
      grep -q '^RESULT: FAIL$' "$scratch/output" &&
      grep -Fq '**FAIL:**' "$GITHUB_STEP_SUMMARY" &&
      ! grep -Fq '**PASS:**' "$GITHUB_STEP_SUMMARY"
      ;;
    SUPERSEDED)
      [[ "$exit_code" == 0 ]] &&
      grep -q '^RESULT: SUPERSEDED' "$scratch/output" &&
      grep -Fq '**SUPERSEDED:**' "$GITHUB_STEP_SUMMARY" &&
      ! grep -q '^RESULT: PASS$' "$scratch/output" &&
      ! grep -Fq '**PASS:**' "$GITHUB_STEP_SUMMARY"
      ;;
  esac || { echo "FAIL fixture: $mode $detail expected=$expected exit=$exit_code"; cat "$scratch/output" "$GITHUB_STEP_SUMMARY"; exit 1; }
  count=$((count + 1))
}

# Exact reproduction of the hosted Swift abandoned false-PASS and the same
# class of incomplete check in every required lane of both reports.
count=0
statuses=(failure cancelled canceled abandoned skipped unknown '' neutral timed_out action_required stale)
for mode in verification products; do
  if [[ "$mode" == verification ]]; then
    lanes=(NORTH_STAR FORMAL HEAVY C SWIFT KOTLIN NIXFREE)
  else
    lanes=(PRODUCTS E2E_IOS E2E_ANDROID E2E_MACOS E2E_LINUX)
  fi
  reset_case
  assert_case "$mode" PASS all-success
  for lane in "${lanes[@]}"; do
    for status in "${statuses[@]}"; do
      reset_case
      export "$lane=$status"
      assert_case "$mode" FAIL "$lane=${status:-<empty>}"
    done
    reset_case
    unset "$lane"
    assert_case "$mode" FAIL "$lane=<unset>"
  done
  for status in "${statuses[@]}"; do
    reset_case
    TIP_RESULT="$status"
    assert_case "$mode" FAIL "tip-status=${status:-<empty>}"
  done
  reset_case
  unset TIP_RESULT
  assert_case "$mode" FAIL tip-status-unset
  reset_case
  unset TIP_IS_TIP
  assert_case "$mode" FAIL tip-output-unset
  reset_case
  TIP_IS_TIP=unknown
  assert_case "$mode" FAIL tip-output-invalid
  reset_case
  unset TIP_REASON
  assert_case "$mode" FAIL tip-reason-unset
  reset_case
  TIP_REASON=unexpected
  assert_case "$mode" FAIL tip-reason-invalid
  reset_case
  TIP_IS_TIP=false TIP_REASON=superseded:tip=abcdef0123456789abcdef0123456789abcdef01:sha=$GITHUB_SHA
  for lane in "${lanes[@]}"; do export "$lane=skipped"; done
  assert_case "$mode" SUPERSEDED genuine-superseded
  TIP_REASON=superseded:tip=abcdef0123456789abcdef0123456789abcdef01:sha=deadbeefdeadbeefdeadbeefdeadbeefdeadbeef
  assert_case "$mode" FAIL wrong-sha
  TIP_REASON=superseded:tip=$GITHUB_SHA:sha=$GITHUB_SHA
  assert_case "$mode" FAIL same-sha
  TIP_REASON=superseded:tip=abcdef0:sha=1234567
  assert_case "$mode" FAIL short-sha-proof
  TIP_REASON=not-a-real-supersede-proof
  assert_case "$mode" FAIL unverified-superseded
  TIP_REASON=superseded:tip=abcdef0123456789abcdef0123456789abcdef01:sha=$GITHUB_SHA
  TIP_RESULT=abandoned
  assert_case "$mode" FAIL failed-tip-cannot-supersede
  TIP_RESULT=success
  for lane in "${lanes[@]}"; do
    for status in success failure abandoned ''; do
      export "$lane=$status"
      assert_case "$mode" FAIL "superseded-but-$lane=${status:-<empty>}"
      export "$lane=skipped"
    done
  done
done
printf '%s scorecard fixtures passed.\n' "$count"
