#!/bin/sh
# Dynamic loader path for Cargo's aarch64-apple-darwin runner.
# Rewrites `.deps/macosx/dyld_library_path` from slice.json through xtask
# before exec, so the sidecar cannot drift from the authoritative file.
set -eu
root=$(CDPATH= cd -- "$(dirname "$0")/.." && pwd -P)
pathfile=$root/.deps/macosx/dyld_library_path
bin=$root/xtask/target/debug/xtask
# The standalone xtask bootstraps the slice itself and never links product
# dylibs. Cargo also uses this runner for that exact host tool. Do not require
# a product slice to build the first slice; other binaries still fail closed.
if [ "$#" -gt 0 ] && [ "$(basename -- "$1")" = xtask ]; then
  candidate_dir=$(CDPATH= cd -- "$(dirname -- "$1")" && pwd -P)
  if [ "$candidate_dir/xtask" = "$bin" ]; then
    exec "$@"
  fi
fi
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
