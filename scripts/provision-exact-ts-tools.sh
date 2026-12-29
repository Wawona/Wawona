#!/usr/bin/env bash
# Shared Linux x86_64 Android/Wear Exact TypeScript tool provisioning.
# Native driver is built from the same immutable Exact checkout as Contract.
# External binaries use the versions selected by Exact's own Tools resolver.
# Only official exact-version npm platform archives; no install scripts.
set -euo pipefail
if [ "$#" -ne 3 ]; then
  echo "usage: $0 EXACT_CHECKOUT OUTPUT_TOOLS_DIR RECEIPT_DIR" >&2
  exit 64
fi
root=$(realpath "$1")
out=$(realpath -m "$2")
proof=$(realpath -m "$3")
test "$(uname -s)" = Linux
test "$(uname -m)" = x86_64
test -f "$root/Cargo.lock"
grep -Fq 'esbuild-0.28.2-tsc-7.0.2' "$root/js/ts-build/src/lib.rs"
test ! -e "$out"
mkdir -p "$out/bin" "$out/lib" "$proof"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
registry=https://registry.npmjs.org
fetch_archive() {
  local pkg=$1 version=$2 label=$3 metadata pack filename expected actual
  metadata="$proof/$label.npm.json"
  pack="$proof/$label.pack.json"
  npm view "$pkg@$version" --registry="$registry" --json > "$metadata"
  jq -e --arg pkg "$pkg" --arg version "$version" '.name==$pkg and .version==$version and (.dist.tarball|startswith("https://registry.npmjs.org/")) and (.dist.integrity|startswith("sha512-"))' "$metadata" >/dev/null
  npm pack "$pkg@$version" --registry="$registry" --ignore-scripts --json --pack-destination "$tmp" > "$pack"
  filename=$(jq -er 'if length==1 then .[0].filename else empty end' "$pack")
  test "$(basename "$filename")" = "$filename"
  expected=$(jq -er '.dist.integrity' "$metadata")
  actual="sha512-$(openssl dgst -sha512 -binary "$tmp/$filename" | openssl base64 -A)"
  test "$expected" = "$actual"
  test "$(jq -er '.[0].integrity' "$pack")" = "$actual"
  printf '%s\t%s\t%s\n' "$pkg" "$version" "$actual" >> "$proof/dist-integrity.tsv"
  mkdir "$tmp/$label"
  tar -tzf "$tmp/$filename" > "$proof/$label.archive-files.txt"
  awk 'substr($0,1,8)!="package/" || $0 ~ /(^|\/)\.\.(\/|$)/ {exit 1}' "$proof/$label.archive-files.txt"
  tar -xzf "$tmp/$filename" -C "$tmp/$label" --no-same-owner --no-same-permissions
  test -z "$(find "$tmp/$label/package" -type l -print -quit)"
}
fetch_archive @esbuild/linux-x64 0.28.2 esbuild
fetch_archive @typescript/typescript-linux-x64 7.0.2 typescript
install -m 755 "$tmp/esbuild/package/bin/esbuild" "$out/bin/esbuild"
# The canonical Exact resolver expects the checker and its standard library
# beside each other. Preserve the official package's entire lib closure.
cp -a "$tmp/typescript/package/lib/." "$out/lib/"
test -f "$out/lib/tsc"
test ! -L "$out/lib/tsc"
test -f "$out/lib/lib.d.ts"
chmod +x "$out/lib/tsc"
"$out/bin/esbuild" --version | tee "$proof/esbuild-version.txt"
"$out/lib/tsc" --version | tee "$proof/tsc-version.txt"
grep -Fx '0.28.2' "$proof/esbuild-version.txt"
grep -F '7.0.2' "$proof/tsc-version.txt"
(
  cd "$root"
  cargo +1.100.1 build --locked --offline --profile host-dev -p exact-js-ts-build --bin exact-ts-build
  install -m 755 target/host-dev/exact-ts-build "$out/bin/exact-ts-build"
  git rev-parse HEAD > "$proof/driver-source.txt"
)
(cd "$out" && find bin lib -type f -print0 | LC_ALL=C sort -z | xargs -0 sha256sum) > "$proof/tools.sha256"
