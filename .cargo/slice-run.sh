#!/bin/sh
# Dynamic loader path for Cargo's aarch64-apple-darwin runner.
# Directories come from slice.json lib_dirs. Absolute install names are
# rewritten on the launched binary when they do not exist on disk.
set -eu
root=$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)
json=$root/.deps/macosx/slice.json
if [ ! -f "$json" ]; then
  echo "native slice missing: $json" >&2
  echo "Run: cargo xtask deps get macosx" >&2
  echo "Tests: cargo xtask rust-test -- -p wawona <filter>" >&2
  exit 1
fi
body=$(sed -n 's/.*"lib_dirs":\[\([^]]*\)\].*/\1/p' "$json")
if [ -z "$body" ]; then
  echo "slice.json lib_dirs is empty: $json" >&2
  exit 1
fi
path=$(printf '%s\n' "$body" | tr ',' '\n' | tr -d '"' | paste -sd: -)
case $path in
  /opt/homebrew/*|/usr/local/*|/opt/local/*|/nix/store/*)
    echo "refusing unmanaged library path in slice.json" >&2
    exit 1
    ;;
esac
DYLD_LIBRARY_PATH=$path exec "$@"
