#!/bin/sh
# Actual Cargo runner regression using two tiny native fixtures, no SDK build.
set -eu
[ "$(uname -s):$(uname -m)" = Darwin:arm64 ] || { echo 'requires macOS arm64' >&2; exit 1; }
root=$(CDPATH= cd -- "$(dirname "$0")/.." && pwd -P)
fixture=$(mktemp -d "${TMPDIR:-/tmp}/wawona-bootstrap.XXXXXXXX")
trap 'rm -rf "$fixture"' EXIT HUP INT TERM
mkdir -p "$fixture/.cargo" "$fixture/xtask/src" "$fixture/product/src"
cp "$root/.cargo/slice-run.sh" "$fixture/.cargo/slice-run.sh"
cat > "$fixture/.cargo/config.toml" <<'CONFIG'
[alias]
xtask = "run --quiet --manifest-path xtask/Cargo.toml --"
[target.aarch64-apple-darwin]
runner = ".cargo/slice-run.sh"
CONFIG
for n in xtask product; do
  printf '[package]\nname = "%s"\nversion = "0.0.0"\nedition = "2021"\n[workspace]\n' "$n" > "$fixture/$n/Cargo.toml"
  printf 'fn main() { println!("%s fixture reached"); }\n' "$n" > "$fixture/$n/src/main.rs"
done
cd "$fixture"
# Force a local target dir distinct from the caller's environment.
unset CARGO_TARGET_DIR
cargo xtask deps get macosx --build > host.log 2>&1
grep -q 'xtask fixture reached' host.log
if cargo run --quiet --manifest-path product/Cargo.toml > product.log 2>&1; then exit 1; fi
grep -q 'native slice sidecar missing' product.log
! grep -q 'product fixture reached' product.log
cp xtask/target/debug/xtask product/target/debug/xtask
if .cargo/slice-run.sh product/target/debug/xtask > foreign.log 2>&1; then exit 1; fi
grep -q 'native slice sidecar missing' foreign.log
mkdir -p .deps/macosx
printf '%s\n' "$fixture/.deps/macosx/pkg/test/lib" > .deps/macosx/dyld_library_path
cargo run --quiet --manifest-path product/Cargo.toml > ready.log 2>&1
grep -q 'product fixture reached' ready.log
printf 'macOS host bootstrap and fail-closed product runner: PASS\n'
