#!/usr/bin/env bash
# Real negative regression: changed source content with identical mtimes and
# package identity. Wrong cargo output is observed (some versions can rebuild);
# the harness MUST separate keys and clean local package outputs on fallback.
set -euo pipefail
script_dir="$(cd "$(dirname "$0")" && pwd)"
temp="$(mktemp -d)"
trap 'rm -rf "$temp"' EXIT
export CARGO_TARGET_DIR="$temp/shared"
for tree in a b; do
  mkdir -p "$temp/$tree/src"
  printf '[package]\nname="wwn-cache-identity-probe"\nversion="0.0.0"\nedition="2021"\n' > "$temp/$tree/Cargo.toml"
  printf 'fn main(){println!("source-%s");}\n' "$tree" > "$temp/$tree/src/main.rs"
  git -C "$temp/$tree" init -q
  git -C "$temp/$tree" add Cargo.toml src/main.rs
  git -C "$temp/$tree" -c user.name=CacheProbe -c user.email=probe@example.invalid commit -qm "probe source"
  touch -d '2025-01-01T00:00:00Z' "$temp/$tree/Cargo.toml" "$temp/$tree/src/main.rs"
done
a_key="$(python3 "$script_dir/core-source-identity.py" "$temp/a")"
b_key="$(python3 "$script_dir/core-source-identity.py" "$temp/b")"
test "$a_key" != "$b_key"
test "$(stat -c %Y "$temp/a/src/main.rs")" = "$(stat -c %Y "$temp/b/src/main.rs")"
cargo build --quiet --offline --manifest-path "$temp/a/Cargo.toml"
test "$("$CARGO_TARGET_DIR/debug/wwn-cache-identity-probe")" = source-a
cargo build --quiet --offline --manifest-path "$temp/b/Cargo.toml"
naive="$("$CARGO_TARGET_DIR/debug/wwn-cache-identity-probe")"
printf 'same_source_mtime=%s\nsource_a_key=%s\nsource_b_key=%s\nnaive_shared_output=%s\n' "$(stat -c %Y "$temp/a/src/main.rs")" "$a_key" "$b_key" "$naive"
cargo clean --quiet --manifest-path "$temp/b/Cargo.toml" -p wwn-cache-identity-probe
cargo build --quiet --offline --manifest-path "$temp/b/Cargo.toml"
test "$("$CARGO_TARGET_DIR/debug/wwn-cache-identity-probe")" = source-b
printf 'clean_workspace_output=source-b\nverdict=pass\n'
