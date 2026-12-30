#!/usr/bin/env bash
# Reuse the pinned Exact workspace lock and its existing compiler artifacts.
set -euo pipefail
tests=$(cd "$(dirname "$0")" && pwd -P)
root=$(cd "$tests/../../.." && pwd -P)
mkdir -p "${1:?output directory required}"
out=$(cd "$1" && pwd -P)
cd "${EXACT_ROOT:?point EXACT_ROOT at the pinned Exact checkout}"
pin=$(sed -n 's/^pinned_commit = "\([0-9a-f]*\)"$/\1/p' "$root/exact3-integration.toml")
[[ $(git rev-parse HEAD) == "$pin" && apps/wawona -ef "$tests/.." ]]
git diff --quiet HEAD --
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"
lib="$CARGO_TARGET_DIR/debug"
crates=(contract exact-core-engine exact-scene exact-engine-api exact-core-plan exact-core-link exact-plan)
build=()
flags=()
for crate in "${crates[@]}"; do
  build+=(-p "$crate")
  name=${crate//-/_}
  flags+=(--extern "$name=$lib/lib$name.rlib")
done
cargo build --locked --offline -j1 --lib --bin contract "${build[@]}"
for dir in "$lib"/build/*/*/out "$lib"/deps; do
  if [[ -d "$dir" ]]; then flags+=("-Ldependency=$dir"); fi
done
rustc --edition=2021 "${flags[@]}" "$tests/engine.rs" -o "$out/engine"
"$lib/contract" build apps/wawona/app.contract --target ios --json -o "$out/ios.plan" >"$out/compile.json"
"$out/engine" "$out/ios.plan"
for bundle in "${@:2}"; do
  cmp "$out/ios.plan" "$bundle/hello.plan"
  cmp "$out/app.ibc" "$bundle/app.ibc"
done
