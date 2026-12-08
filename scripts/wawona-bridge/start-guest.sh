#!/usr/bin/env bash
# Start wawona-guest-agent (virland scripts/start-guest.sh shape).
# Run inside Linux (Apple Container / UTM / Colima) or locally for smoke.
set -euo pipefail
REPO="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
SOCK="${WAWONA_BRIDGE_SOCK:-/tmp/wawona-bridge.sock}"
POOL="${WAWONA_BRIDGE_POOL:-/tmp/wawona-bridge.pool}"

BIN="$REPO/crates/wawona-guest-agent/target/release/wawona-guest-agent"
if [[ ! -x "$BIN" ]]; then
  echo "[guest] building wawona-guest-agent…"
  cargo build --manifest-path "$REPO/crates/wawona-guest-agent/Cargo.toml" --release
fi

MODE="${1:-serve}"
shift || true
# Apple Container: pass --listen and publish the sock (host dials).
case "$MODE" in
  serve)
    echo "[guest] serve control=$SOCK pool=$POOL"
    exec "$BIN" serve --control "$SOCK" --pool "$POOL" "$@"
    ;;
  freshness)
    echo "[guest] freshness control=$SOCK pool=$POOL"
    exec "$BIN" freshness --control "$SOCK" --pool "$POOL" "$@"
    ;;
  *)
    echo "usage: $0 [serve|freshness] [agent args…]" >&2
    echo "  Apple Container: add --listen; host uses wawona-bridge-host --dial" >&2
    exit 2
    ;;
esac
