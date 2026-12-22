#!/bin/sh
# Dynamic loader path for Cargo's aarch64-apple-darwin runner.
# Rewrites `.deps/macosx/dyld_library_path` from slice.json through xtask
# before exec, so the sidecar cannot drift from the authoritative file.
set -eu
root=$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)
pathfile=$root/.deps/macosx/dyld_library_path
bin=$root/xtask/target/debug/xtask
if [ -x "$bin" ]; then
  "$bin" write-slice-dyld || exit 1
fi
if [ ! -f "$pathfile" ]; then
  echo "native slice sidecar missing: $pathfile" >&2
  echo "Run: cargo xtask deps get macosx" >&2
  echo "Tests: cargo xtask test macos -- <filter>" >&2
  exit 1
fi
path=$(tr -d '\n' <"$pathfile")
if [ -z "$path" ]; then
  echo "dyld_library_path is empty: $pathfile" >&2
  exit 1
fi
DYLD_LIBRARY_PATH=$path exec "$@"
