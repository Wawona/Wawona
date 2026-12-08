#!/usr/bin/env bash
# Run several synthetic Wayland SHM clients in Apple Container and dial them
# from wawona-bridge-host via --publish-socket.
#
# Unix sockets cannot be bind-mounted into Apple Container VMs (EOPNOTSUPP).
# Guests listen; host dials the published sockets.
set -euo pipefail
REPO="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
RUN="${WAWONA_BRIDGE_DIR:-/tmp/wawona-bridge-run}"
AGENT_DIR="${WAWONA_LINUX_GUEST_AGENT_DIR:-$REPO/.build/linux-guest-agent}"
HOST_BIN="${WAWONA_BRIDGE_HOST:-$REPO/target/release/wawona-bridge-host}"
FRAMES="${WAWONA_BRIDGE_FRAMES:-30}"
FPS="${WAWONA_BRIDGE_FPS:-30}"

mkdir -p "$RUN" "$AGENT_DIR"
[[ -x "$HOST_BIN" ]] || {
  echo "[multi] building wawona-bridge-host…"
  cargo build --manifest-path "$REPO/crates/wawona-bridge/Cargo.toml" --release --bin wawona-bridge-host
  HOST_BIN="$REPO/target/release/wawona-bridge-host"
}
[[ -x "$AGENT_DIR/wawona-guest-agent" ]] || {
  echo "[multi] need linux ELF at $AGENT_DIR/wawona-guest-agent"
  echo "        build inside: container run … rust:1-bookworm cargo build -p wawona-guest-agent"
  exit 1
}

truncate -s 256M "$RUN/wawona-bridge.pool"
cleanup() {
  for i in 1 2 3; do container rm -f "wawona-wl-app$i" >/dev/null 2>&1 || true; done
}
trap cleanup EXIT

start_guest() {
  local id=$1 w=$2 h=$3
  local hsock="$RUN/guest${id}.sock"
  rm -f "$hsock"
  container run --rm -d --name "wawona-wl-app$id" \
    --publish-socket "$hsock:/tmp/guest.sock" \
    --mount "type=bind,source=$AGENT_DIR,target=/opt/wawona,readonly" \
    --mount "type=bind,source=$RUN,target=/bridge" \
    --entrypoint /opt/wawona/wawona-guest-agent \
    debian:bookworm-slim \
    freshness --listen --control /tmp/guest.sock --pool /bridge/wawona-bridge.pool \
      --width "$w" --height "$h" --frames "$FRAMES" --fps "$FPS"
}

echo "[multi] starting 3 Apple Container guests…"
start_guest 1 320 240
start_guest 2 640 360
start_guest 3 480 480

for i in 1 2 3; do
  for _ in $(seq 1 80); do
    [[ -S "$RUN/guest$i.sock" ]] && break
    sleep 0.25
  done
  [[ -S "$RUN/guest$i.sock" ]] || { echo "guest$i sock missing"; exit 1; }
done

echo "[multi] host dialing…"
"$HOST_BIN" \
  --dial "$RUN/guest1.sock" \
  --dial "$RUN/guest2.sock" \
  --dial "$RUN/guest3.sock" \
  --pool "$RUN/wawona-bridge.pool" \
  --shm-size-mb 256 | tee "$RUN/host-multi.log"

echo "[multi] OK (see $RUN/host-multi.log)"
