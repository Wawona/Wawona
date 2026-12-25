#!/usr/bin/env bash
# End-to-end host+guest freshness smoke (virland smoke_test_host.py role).
# Rust/bash only. No Python.
set -euo pipefail
umask 077
REPO="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$REPO"

echo "[smoke] build host + guest"
cargo build --manifest-path crates/wawona-bridge/Cargo.toml --release --bin wawona-bridge-host
cargo build --manifest-path crates/wawona-guest-agent/Cargo.toml --release

RUN="$(mktemp -d)"
SOCK="$RUN/control.sock"
POOL="$RUN/pool"

HOST_BIN=crates/wawona-bridge/target/release/wawona-bridge-host
GUEST_BIN=crates/wawona-guest-agent/target/release/wawona-guest-agent

"$HOST_BIN" --control "$SOCK" --pool "$POOL" --shm-size-mb 256 &
HOST_PID=$!
cleanup() { kill "$HOST_PID" 2>/dev/null || true; wait "$HOST_PID" 2>/dev/null || true; rm -rf -- "$RUN"; }
trap cleanup EXIT

for _ in $(seq 1 50); do
  [[ -S "$SOCK" ]] && break
  sleep 0.05
done
[[ -S "$SOCK" ]] || { echo "host sock missing"; exit 1; }

"$GUEST_BIN" freshness --control "$SOCK" --pool "$POOL" --frames 45 --fps 60 --done "$RUN/done"

echo "[smoke] running cargo xtask proof mac-rootless"
cargo xtask proof mac-rootless --frames 45 --fps 60

TIP_APP="${WAWONA_APP_PATH:-/tmp/wawona-macos-tip/Wawona.app}"
if [[ -d "$TIP_APP" ]]; then
  echo "[smoke] product rootless present (in-app bridge listener; no wawona-bridge-host)"
  export WAWONA_APP_PATH="$TIP_APP"
  cargo xtask proof mac-rootless-product --frames 45 --fps 60 --skip-tip-build
else
  echo "[smoke] skip mac-rootless-product (no tip at $TIP_APP; run cargo xtask tip macos)"
fi

echo "[smoke] OK"
