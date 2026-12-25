#!/usr/bin/env bash
# Source only the exact reviewed file from the immutable public tool checkout.
# No network or secret access here: owner-private worker fetches the handoff.
set -euo pipefail
umask 077
die(){ printf '%s\n' 'private gallery handoff verification failed; no staging authorized' >&2; exit 1; }
sha(){ sha256sum -- "$1" | awk '{print $1}'; }
hash(){ [[ "$1" =~ ^[0-9a-f]{64}$ ]]; }
pin(){ [[ "$1" =~ ^[0-9a-f]{40}$ ]]; }
num(){ [[ "$1" =~ ^[1-9][0-9]{0,15}$ ]]; }
file(){ [[ -f "$1" && ! -L "$1" ]]; }
safe_count(){
  file "$1" || die
  [[ "$(wc -c < "$1")" -le 16777216 ]] || die
  jq -er 'if type=="object" and all(.[]; (.state=="sanitized" or .state=="quarantined")) then [.[]|select(.state=="sanitized")]|length else error("invalid receipts") end' "$1" 2>/dev/null || die
}
validate_marker(){
  file "$1" || die
  [[ "$(wc -c < "$1")" -le 4096 ]] || die
  jq -e 'type=="object" and (keys|sort)==(["schema_version","run_id","artifact_id","zip_sha256","candidates","source_pin","receipts_sha256","sanitized_count"]|sort)
    and .schema_version==1 and (.run_id|type=="string" and test("^[1-9][0-9]{0,15}$"))
    and (.artifact_id|type=="string" and test("^[1-9][0-9]{0,15}$"))
    and (.zip_sha256|type=="string" and test("^[0-9a-f]{64}$"))
    and (.source_pin|type=="string" and test("^[0-9a-f]{40}$"))
    and (.receipts_sha256|type=="string" and test("^[0-9a-f]{64}$"))
    and (.candidates|type=="number" and floor==. and .>=1 and .<=16)
    and (.sanitized_count|type=="number" and floor==. and .>=1 and .<=40000)
    and .candidates<=.sanitized_count' "$1" >/dev/null 2>&1 || die
}
marker_matches_receipts(){
  validate_marker "$1"
  file "$2" || die
  [[ "$(sha "$2")" == "$(jq -r .receipts_sha256 "$1")" ]] || die
  [[ "$(safe_count "$2")" == "$(jq -r .sanitized_count "$1")" ]] || die
}
make_marker(){
  local run="$1" aid="$2" digest="$3" count="$4" source="$5" receipts="$6" out="$7"
  num "$run" && num "$aid" && hash "$digest" && pin "$source" && [[ "$count" =~ ^([1-9]|1[0-6])$ ]] || die
  file "$receipts" && [[ ! -e "$out" && ! -L "$out" ]] || die
  local n; n="$(safe_count "$receipts")"
  jq -n --arg run "$run" --arg aid "$aid" --arg digest "$digest" --arg source "$source" --arg rs "$(sha "$receipts")" --argjson count "$count" --argjson n "$n"     '{schema_version:1,run_id:$run,artifact_id:$aid,zip_sha256:$digest,candidates:$count,source_pin:$source,receipts_sha256:$rs,sanitized_count:$n}' >"$out"
  marker_matches_receipts "$out" "$receipts"
}
# A handoff has exactly the marker fields plus two independently asserted verification gates.
# No filenames, Library IDs, source keys, content, or other private metadata.
verify(){
  local marker="$1" receipt="$2" receipts="$3" attempt="$4"
  [[ "$attempt" == 1 ]] || die
  marker_matches_receipts "$marker" "$receipts"
  file "$receipt" && [[ "$(wc -c < "$receipt")" -le 4096 ]] || die
  jq -e --slurpfile marker "$marker" '
    type=="object" and (keys|sort)==(($marker[0]|keys)+["canonical_verified","library_readback_identical"]|sort)
    and .canonical_verified==true and .library_readback_identical==true
    and (del(.canonical_verified,.library_readback_identical)==$marker[0])' "$receipt" >/dev/null 2>&1 || die
  echo 'private gallery handoff verified; staging may proceed'
}
mode="${1:-}"; shift || die
case "$mode" in
  make) [[ "$#" == 7 ]] || die; make_marker "$@";;
  verify) [[ "$#" == 4 ]] || die; verify "$@";;
  check-marker) [[ "$#" == 2 ]] || die; marker_matches_receipts "$@";;
  *) die;;
esac

