#!/usr/bin/env bash
# Required CI conclusions are an allowlist, not a blacklist. A provider may
# add states (e.g. "abandoned") without changing our eligibility to promote.
set -euo pipefail

mode="${1-}"
case "$mode" in
  verification)
    heading="Verification"
    description="Safety checks on shared helpers. Not the full app installers."
    rows=(
      "North Star laws:${NORTH_STAR-}"
      "Rust proofs:${FORMAL-}"
      "Rust fuzz:${HEAVY-}"
      "C helpers:${C-}"
      "Swift policy:${SWIFT-}"
      "Kotlin / Android lint:${KOTLIN-}"
      "No Nix in tree:${NIXFREE-}"
    )
    ;;
  products)
    heading="Gate: products"
    description="Every required product and GUI smoke must pass."
    rows=(
      "Product matrix (ci-product-matrix.json):${PRODUCTS-}"
      "iOS opens:${E2E_IOS-}"
      "Android opens:${E2E_ANDROID-}"
      "macOS opens:${E2E_MACOS-}"
      "Linux catalog:${E2E_LINUX-}"
    )
    ;;
  *)
    echo "::error::Unknown required scorecard mode." >&2
    exit 2
    ;;
esac

: "${GITHUB_STEP_SUMMARY:?GITHUB_STEP_SUMMARY is required}"
tip_result="${TIP_RESULT-}"
tip_is_tip="${TIP_IS_TIP-}"
tip_reason="${TIP_REASON-}"

# Preserve known provider details in the report; do not render arbitrary
# unknown strings as Markdown or interpret them as a successful outcome.
word() {
  case "$1" in
    success) printf 'PASS' ;;
    failure|cancelled|canceled|abandoned|skipped|neutral|timed_out|action_required|stale)
      printf 'FAIL (%s)' "$1" ;;
    '') printf 'FAIL (missing)' ;;
    *) printf 'FAIL (unrecognized status)' ;;
  esac
}

{
  printf '# %s\n\n%s\n\n' "$heading" "$description"
  printf '| Check | Result |\n|---|---|\n'
} >> "$GITHUB_STEP_SUMMARY"

# A run may be inapplicable only when the tip job *succeeded* and emitted
# the structured supersede proof for this exact SHA. All lanes must actually
# have been skipped by that decision. Never call an absent/failed tip "old".
superseded=false
tip_ok=false
if [[ "$tip_result" == success ]]; then
  if [[ "$tip_is_tip" == true ]]; then
    case "$tip_reason" in
      force|event:workflow_dispatch|event:schedule|event:release|workflow_call:?*|missing-sha-or-ref|pull_request|tip-unresolved|branch-tip)
        tip_ok=true ;;
    esac
  elif [[ "$tip_is_tip" == false ]] &&
       [[ "$tip_reason" =~ ^superseded:tip=([0-9a-f]{40}):sha=([0-9a-f]{40})$ ]]; then
    newer="${BASH_REMATCH[1]}"
    checked="${BASH_REMATCH[2]}"
    if [[ "${GITHUB_SHA-}" =~ ^[0-9a-f]{40}$ ]] &&
       [[ "$checked" == "$GITHUB_SHA" && "$newer" != "$checked" ]]; then
      superseded=true
      tip_ok=true
      for pair in "${rows[@]}"; do
        [[ "${pair#*:}" == skipped ]] || tip_ok=false
      done
    fi
  fi
fi

if [[ "$superseded" == true && "$tip_ok" == true ]]; then
  {
    printf '| Tip applicability | SUPERSEDED |\n'
    for pair in "${rows[@]}"; do
      printf '| %s | NOT APPLICABLE (superseded) |\n' "${pair%%:*}"
    done
    printf '\n## Verdict\n\n**SUPERSEDED:** newer tip `%s` replaced `%s`; this is not verification or promotion evidence.\n' "$newer" "$checked"
  } >> "$GITHUB_STEP_SUMMARY"
  echo "RESULT: SUPERSEDED (not a pass; inspect the newer SHA)"
  exit 0
fi

fail=0
if [[ "$tip_ok" == true && "$tip_is_tip" == true ]]; then
  printf '| Tip applicability | PASS |\n' >> "$GITHUB_STEP_SUMMARY"
else
  printf '| Tip applicability | FAIL (missing or invalid tip proof) |\n' >> "$GITHUB_STEP_SUMMARY"
  printf '::error::Tip applicability was not established (status=%q, is_tip=%q, reason=%q).\n' "$tip_result" "$tip_is_tip" "$tip_reason"
  fail=1
fi

for pair in "${rows[@]}"; do
  name="${pair%%:*}"
  result="${pair#*:}"
  label="$(word "$result")"
  printf '| %s | %s |\n' "$name" "$label" >> "$GITHUB_STEP_SUMMARY"
  printf '%s -> %s\n' "$name" "$label"
  if [[ "$result" != success ]]; then
    printf '::error::%s did not succeed (status=%q).\n' "$name" "$result"
    fail=1
  fi
done

if [[ "$fail" == 0 ]]; then
  printf '\n## Verdict\n\n**PASS:** all required check jobs succeeded for this tip.\n' >> "$GITHUB_STEP_SUMMARY"
  echo 'RESULT: PASS'
else
  printf '\n## Verdict\n\n**FAIL:** missing or unsuccessful required check(s). Do not promote.\n' >> "$GITHUB_STEP_SUMMARY"
  echo 'RESULT: FAIL'
fi
exit "$fail"
