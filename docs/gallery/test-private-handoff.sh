#!/usr/bin/env bash
set -euo pipefail
here="$(cd -- "$(dirname -- "$0")" && pwd)"
guard="$here/private-handoff.sh"
work="$(mktemp -d)"; trap 'rm -rf -- "$work"' EXIT
cd "$work"
pin="$(printf 'a%.0s' {1..40})"; sha="$(printf 'b%.0s' {1..64})"
printf '%s\n' '{"a":{"fingerprint":"test-artifact-a","state":"sanitized"},"b":{"fingerprint":"test-artifact-b","state":"sanitized"}}' > prior.json
pass=0
expect_fail(){ if bash "$guard" "$@" >/dev/null 2>&1; then echo 'unexpected staging authorization' >&2; exit 1; fi; pass=$((pass+1)); }
bash "$guard" make 101 201 "$sha" 2 "$pin" prior.json first.json
jq '. + {canonical_verified:true,library_readback_identical:true}' first.json > first-receipt.json
bash "$guard" verify first.json first-receipt.json prior.json 1
pass=$((pass+1))
# Metadata-only run carries exact marker, unchanged receipt index.
cp first.json carried.json; cp prior.json carried-index.json
bash "$guard" verify carried.json first-receipt.json carried-index.json 1
pass=$((pass+1))
# Missing, stale, unverified, extra/private fields and symlink fail closed.
expect_fail verify first.json missing.json prior.json 1
expect_fail verify first.json first-receipt.json prior.json 2
jq '.canonical_verified=false' first-receipt.json > false.json
expect_fail verify first.json false.json prior.json 1
jq '.library_readback_identical=false' first-receipt.json > false2.json
expect_fail verify first.json false2.json prior.json 1
jq '. + {library_id:"private-id"}' first-receipt.json > extra.json
expect_fail verify first.json extra.json prior.json 1
jq '.artifact_id="999"' first-receipt.json > wrong.json
expect_fail verify first.json wrong.json prior.json 1
jq '.zip_sha256="aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"' first-receipt.json > wrong2.json
expect_fail verify first.json wrong2.json prior.json 1
ln -s prior.json symlink.json
expect_fail verify first.json first-receipt.json symlink.json 1
ln -s first-receipt.json receipt-link.json
expect_fail verify first.json receipt-link.json prior.json 1
expect_fail make 101 201 "$sha" 17 "$pin" prior.json too-many.json
expect_fail make 101 201 "$sha" 2 "$pin" prior.json first.json
# New stage cannot use old verified handoff. State changes only when current
# private review archive exists, and the next run needs its exact marker.
jq '.c={fingerprint:"test-artifact-c",state:"sanitized"}' prior.json > next.json
expect_fail verify first.json first-receipt.json next.json 1
bash "$guard" make 102 202 "$sha" 1 "$pin" next.json next-marker.json
expect_fail verify next-marker.json first-receipt.json next.json 1
jq '. + {canonical_verified:true,library_readback_identical:true}' next-marker.json > next-receipt.json
bash "$guard" verify next-marker.json next-receipt.json next.json 1
pass=$((pass+1))
# Even if a queued second stage obtains a new prior, it cannot stage without its receipt.
expect_fail verify next-marker.json first-receipt.json next.json 1
echo "$pass handoff tests passed (good, carried state, replay, retry, schema, cap, stale archive, new receipt)"

