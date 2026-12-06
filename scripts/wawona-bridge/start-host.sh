#!/usr/bin/env bash
# Start wawona-bridge-host (virland scripts/start-host.sh shape).
set -euo pipefail
REPO="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
DIR="${WAWONA_BRIDGE_DIR:-/tmp}"
SOCK="${WAWONA_BRIDGE_SOCK:-$DIR/wawona-bridge.sock}"
POOL="${WAWONA_BRIDGE_POOL:-$DIR/wawona-bridge.pool}"

mkdir -p "$DIR"
[[ -f "$POOL" ]] || truncate -s 256M "$POOL"
rm -f "$SOCK"

BIN="$REPO/crates/wawona-bridge/target/release/wawona-bridge-host"
if [[ ! -x "$BIN" ]]; then
  echo "[host] building wawona-bridge-host…"
  cargo build --manifest-path "$REPO/crates/wawona-bridge/Cargo.toml" --release --bin wawona-bridge-host
fi

echo "[host] waiting for guest on $SOCK (start guest with scripts/wawona-bridge/start-guest.sh)"
exec "$BIN" --control "$SOCK" --pool "$POOL" --shm-size-mb 256 "$@"
