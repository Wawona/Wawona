# Source inside the guest after start-guest.sh serve.
#   source scripts/wawona-bridge/guest-env.sh
export WAWONA_BRIDGE_SOCK="${WAWONA_BRIDGE_SOCK:-/tmp/wawona-bridge.sock}"
export WAWONA_BRIDGE_POOL="${WAWONA_BRIDGE_POOL:-/tmp/wawona-bridge.pool}"
export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/tmp/wawona-xdg-$UID}"
mkdir -p "$XDG_RUNTIME_DIR"
chmod 700 "$XDG_RUNTIME_DIR" 2>/dev/null || true
# Future: WAYLAND_DISPLAY=wayland-wawona when real proxy socket lands.
export WAWONA_BRIDGE=1
echo "[guest-env] WAWONA_BRIDGE_SOCK=$WAWONA_BRIDGE_SOCK"
echo "[guest-env] pool=$WAWONA_BRIDGE_POOL"
