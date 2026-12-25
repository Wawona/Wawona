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
# Final-drain edge: zero staged pixels, but a new candidate-local quarantine.
fingerprint="$(printf 'd%.0s' {1..64})"; opaque="sha256:$(printf 'e%.0s' {1..64})"
jq --arg k "$opaque" --arg fp "$fingerprint" '.[$k]={state:"quarantined",fingerprint:$fp,reason:"unsupported-image-depth"}' next.json > drained.json
bash "$guard" make-empty 103 203 "$sha" "$pin" next-marker.json next-receipt.json next.json drained.json 1 drained-marker.json
jq -e '.candidates==0 and .sanitized_count==3 and .run_id=="103"' drained-marker.json >/dev/null
jq '. + {canonical_verified:true,library_readback_identical:true}' drained-marker.json > drained-receipt.json
bash "$guard" verify drained-marker.json drained-receipt.json drained.json 1
pass=$((pass+1))
# Ordinary make may never create a zero candidate marker.
expect_fail make 103 203 "$sha" 0 "$pin" drained.json bad-zero.json
# No additions, stale/wrong handoff, repeated run, or rerun cannot authorize.
expect_fail make-empty 103 203 "$sha" "$pin" next-marker.json next-receipt.json next.json next.json 1 no-change.json
expect_fail make-empty 103 203 "$sha" "$pin" next-marker.json first-receipt.json next.json drained.json 1 stale-empty.json
expect_fail make-empty 102 203 "$sha" "$pin" next-marker.json next-receipt.json next.json drained.json 1 replay-empty.json
expect_fail make-empty 103 202 "$sha" "$pin" next-marker.json next-receipt.json next.json drained.json 1 replay-artifact.json
expect_fail make-empty 103 203 "$sha" "$pin" next-marker.json next-receipt.json next.json drained.json 2 retry-empty.json
# Cannot replace prior state, add unverified sanitized receipts, or smuggle
# raw metadata/unknown reason into a new quarantined receipt.
jq '.a.fingerprint="changed"' drained.json > changed-empty.json
expect_fail make-empty 103 203 "$sha" "$pin" next-marker.json next-receipt.json next.json changed-empty.json 1 mismatch-empty.json
jq 'del(.a)' drained.json > removed-empty.json
expect_fail make-empty 103 203 "$sha" "$pin" next-marker.json next-receipt.json next.json removed-empty.json 1 removed-marker.json
jq --arg k "$opaque" '.[$k].state="sanitized"' drained.json > new-sanitized.json
expect_fail make-empty 103 203 "$sha" "$pin" next-marker.json next-receipt.json next.json new-sanitized.json 1 bad-empty.json
jq --arg k "$opaque" '.[$k].reason="https://private.invalid/test"' drained.json > raw-reason.json
expect_fail make-empty 103 203 "$sha" "$pin" next-marker.json next-receipt.json next.json raw-reason.json 1 bad-reason.json
jq --arg k "$opaque" '.[$k].url="private"' drained.json > raw-url.json
expect_fail make-empty 103 203 "$sha" "$pin" next-marker.json next-receipt.json next.json raw-url.json 1 bad-url.json
jq --arg k "$opaque" '.raw_identity=.[$k] | del(.[$k])' drained.json > raw-key.json
expect_fail make-empty 103 203 "$sha" "$pin" next-marker.json next-receipt.json next.json raw-key.json 1 bad-key.json
# After the empty archive is itself independently verified, another zero batch
# or later normal batch may proceed. It cannot skip the new handoff.
expect_fail verify drained-marker.json next-receipt.json drained.json 1
echo "$pass handoff tests passed (including zero-image quarantine-only final drain)"

