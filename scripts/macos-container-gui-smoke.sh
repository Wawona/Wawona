#!/usr/bin/env bash
# macOS Relay container GUI smoke: Apple Containerization + waypipe-over-vsock → Wawona.
#
# Product display path (not optional):
#   guest Wayland client
#     → guest waypipe (server)
#     → virtio-vsock (--wayland-vsock-port)
#     → host waypipe (client / SplitFD)
#     → Wawona wayland-0
#     → iland Present
#
# vsock alone is NOT a display path. It only carries bytes. waypipe speaks
# Wayland (and SHM buffers) across that transport. There is no vsock-native
# Wayland substitute in this smoke.
#
# Requires: live Wawona compositor (wayland-0), Apple container apiserver,
# tip/local wwn-containerd with --waypipe-guest-root, waypipe-guest-root,
# host waypipe (WWNP_WAYPIPE_BIN).
#
# Unblock guest-root (from this Wawona checkout):
#   nix build .#waypipe-guest-root -o /tmp/wawona-waypipe-guest-root
#   export WAWONA_WAYPIPE_GUEST_ROOT=/tmp/wawona-waypipe-guest-root
# Or from sibling wwn-containers:
#   nix build path:../wwn-containers#waypipe-guest-root -o /tmp/wawona-waypipe-guest-root
#
# Same contract as scripts/macos-container-firefox-wayland.sh.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
UID_N="$(id -u)"
RUNTIME="${WAWONA_RUNTIME:-${XDG_RUNTIME_DIR:-/tmp/wawona-${UID_N}}}"
DISPLAY_NAME="${WAYLAND_DISPLAY:-wayland-0}"
SOCKET="${RUNTIME}/${DISPLAY_NAME}"
KERNEL="${WAWONA_VM_KERNEL:-${HOME}/Library/Application Support/com.apple.container/kernels/default.kernel-arm64}"
CONTAINERS_FLAKE="${WAWONA_CONTAINERS_FLAKE:-${ROOT}/../wwn-containers}"

die() { echo "macos-container-gui-smoke: $*" >&2; exit 1; }
warn() { echo "macos-container-gui-smoke: $*" >&2; }

# xtask util::socket_accepts: UnixStream::connect succeeds (not test -S alone).
socket_accepts() {
  nc -U "$1" </dev/null >/dev/null 2>&1
}

resolve_containerd() {
  if [[ -n "${WAWONA_CONTAINERD:-}" && -x "${WAWONA_CONTAINERD}" ]]; then
    echo "${WAWONA_CONTAINERD}"
    return 0
  fi
  local c
  for c in \
    "${ROOT}/.deps/macosx/bundle/Resources/bin/wwn-containerd" \
    "${ROOT}/.deps/macosx/bundle/MacOS/wwn-containerd" \
    /tmp/wawona-macos-tip/Wawona.app/Contents/Resources/bin/wwn-containerd \
    /Applications/Wawona.app/Contents/Resources/bin/wwn-containerd \
    "${HOME}/Wawona/wwn-containers/dependencies/containers/macos/.build/arm64-apple-macosx/release/wwn-containerd" \
    /Users/8amps/Wawona/wwn-containers/dependencies/containers/macos/.build/arm64-apple-macosx/release/wwn-containerd \
    "${HOME}/Wawona/wwn-containers/result-1/bin/wwn-containerd" \
    /Users/8amps/Wawona/wwn-containers/result-1/bin/wwn-containerd
  do
    if [[ -x "${c}" ]]; then
      echo "${c}"
      return 0
    fi
  done
  if command -v wwn-containerd >/dev/null 2>&1; then
    command -v wwn-containerd
    return 0
  fi
  return 1
}

resolve_guest_root() {
  if [[ -n "${WAWONA_WAYPIPE_GUEST_ROOT:-}" ]]; then
    echo "${WAWONA_WAYPIPE_GUEST_ROOT}"
    return 0
  fi
  local d
  for d in \
    /tmp/wawona-waypipe-guest-root \
    "${ROOT}/.deps/macosx/bundle/Resources/bin/waypipe-guest-root" \
    /tmp/wawona-macos-tip/Wawona.app/Contents/Resources/bin/waypipe-guest-root \
    /Applications/Wawona.app/Contents/Resources/bin/waypipe-guest-root \
    "${ROOT}/result-waypipe-guest-root" \
    "${CONTAINERS_FLAKE}/result-waypipe-guest-root" \
    "${HOME}/Wawona/wwn-containers/result-waypipe-guest-root"
  do
    if [[ -x "${d}/bin/waypipe" ]]; then
      echo "${d}"
      return 0
    fi
  done
  return 1
}

resolve_host_waypipe() {
  if [[ -n "${WWNP_WAYPIPE_BIN:-}" && -x "${WWNP_WAYPIPE_BIN}" ]]; then
    echo "${WWNP_WAYPIPE_BIN}"
    return 0
  fi
  local p
  for p in \
    "${ROOT}/.deps/macosx/bundle/Resources/bin/waypipe" \
    "${ROOT}/.deps/macosx/bundle/MacOS/waypipe" \
    /tmp/wawona-macos-tip/Wawona.app/Contents/Resources/bin/waypipe-fds \
    /tmp/wawona-macos-tip/Wawona.app/Contents/Resources/bin/waypipe \
    /Applications/Wawona.app/Contents/Resources/bin/waypipe-fds \
    /Applications/Wawona.app/Contents/Resources/bin/waypipe \
    /tmp/wawona-waypipe-splitfd/bin/waypipe
  do
    if [[ -x "${p}" ]]; then
      echo "${p}"
      return 0
    fi
  done
  if command -v waypipe-fds >/dev/null 2>&1; then
    command -v waypipe-fds
    return 0
  fi
  if command -v waypipe >/dev/null 2>&1; then
    command -v waypipe
    return 0
  fi
  return 1
}

print_guest_root_hint() {
  cat >&2 <<EOF

waypipe-over-vsock is the product GUI path. vsock alone cannot present Wayland.

Build / stage guest waypipe once (from this Wawona checkout):

  nix build .#waypipe-guest-root -o /tmp/wawona-waypipe-guest-root
  export WAWONA_WAYPIPE_GUEST_ROOT=/tmp/wawona-waypipe-guest-root

Or from sibling wwn-containers:

  nix build path:${CONTAINERS_FLAKE}#waypipe-guest-root -o /tmp/wawona-waypipe-guest-root
  export WAWONA_WAYPIPE_GUEST_ROOT=/tmp/wawona-waypipe-guest-root

Then re-run: ./scripts/macos-container-gui-smoke.sh
EOF
}

# Match lab macos-runtime / xtask util::socket_accepts: inode alone is not enough
# (stale wayland-0 yields ECONNREFUSED while test -S still passes).
[[ -S "${SOCKET}" ]] || die "compositor socket missing at ${SOCKET}. Start Wawona tip first."
socket_accepts "${SOCKET}" \
  || die "compositor socket present but not accepting at ${SOCKET} (stale inode?). Clear ${RUNTIME}/{wayland-0,wayland-0.lock,compositor-host.lock} and restart tip --compositor-host."

if ! WCD="$(resolve_containerd)"; then
  die "wwn-containerd not found. Set WAWONA_CONTAINERD (stock Apple container CLI lacks waypipe flags)."
fi
[[ -e "${KERNEL}" ]] || die "kernel missing: ${KERNEL}"

if ! GUEST_ROOT="$(resolve_guest_root)"; then
  warn "guest waypipe missing (need <root>/bin/waypipe)."
  print_guest_root_hint
  exit 1
fi
[[ -x "${GUEST_ROOT}/bin/waypipe" ]] || {
  warn "guest waypipe not executable under ${GUEST_ROOT}"
  print_guest_root_hint
  exit 1
}

if ! HOST_WP="$(resolve_host_waypipe)"; then
  die "host waypipe missing. Set WWNP_WAYPIPE_BIN or use tip Resources/bin/waypipe."
fi

GUEST_BIN="${WAWONA_WAYPIPE_GUEST:-${GUEST_ROOT}/bin/waypipe}"
[[ -x "${GUEST_BIN}" ]] || die "guest waypipe not executable: ${GUEST_BIN}"

export XDG_RUNTIME_DIR="${RUNTIME}"
export WAYLAND_DISPLAY="${DISPLAY_NAME}"
export WWNP_WAYPIPE_BIN="${HOST_WP}"
export WAWONA_WAYPIPE_GUEST="${GUEST_BIN}"
export WAWONA_WAYPIPE_GUEST_ROOT="${GUEST_ROOT}"
export WAWONA_WAYPIPE_NO_GPU="${WAWONA_WAYPIPE_NO_GPU:-1}"

CMD="${1:-/bin/echo CONTAINER-GUI-SMOKE-OK}"
ID="wawona-smoke-$$"

echo "using containerd=${WCD}"
echo "guest-root=${GUEST_ROOT} host-waypipe=${HOST_WP}"
echo "transport=waypipe-over-vsock port=${WAWONA_CONTAINER_VSOCK:-1042}"
exec script -q /dev/null "${WCD}" run \
  --kernel "${KERNEL}" \
  --id "${ID}" \
  -m "${WAWONA_CONTAINER_MEMORY:-2048}" \
  --wayland-vsock-port "${WAWONA_CONTAINER_VSOCK:-1042}" \
  --waypipe-guest-bin "${GUEST_BIN}" \
  --waypipe-guest-root "${GUEST_ROOT}" \
  -i "${WAWONA_CONTAINER_IMAGE:-docker.io/library/alpine:3.20}" \
  /bin/sh -c "${CMD}"
