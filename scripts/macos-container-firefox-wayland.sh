#!/usr/bin/env bash
# macOS Apple Containerization: Firefox as a Wayland client into Wawona.
#
# Boots a Linux guest via wwn-containerd (Containerization.framework), injects
# guest waypipe over vsock, and runs Firefox with MOZ_ENABLE_WAYLAND=1 so the
# window appears on Wawona Present (iland). Not UTM/QEMU. Not Colima catalog.
#
# Usage:
#   scripts/macos-container-firefox-wayland.sh --help
#   scripts/macos-container-firefox-wayland.sh --check   # preconditions only
#   scripts/macos-container-firefox-wayland.sh           # run Firefox
#   scripts/macos-container-firefox-wayland.sh --cleanup # stop leftover id
#
# Prerequisites (see companion .md):
#   - Wawona tip compositor with wayland-0 under XDG_RUNTIME_DIR
#   - Apple container apiserver (`container system start`) + kernel
#   - wwn-containerd (tip / nix / local SwiftPM build)
#   - waypipe-guest-root (nix build .#waypipe-guest-root from wwn-containers)
#   - host waypipe with SplitFD (WWNP_WAYPIPE_BIN / tip Resources/bin/waypipe)
#
# Env overrides:
#   WAWONA_RUNTIME / XDG_RUNTIME_DIR / WAYLAND_DISPLAY
#   WAWONA_CONTAINERD / WAWONA_VM_KERNEL
#   WAWONA_WAYPIPE_GUEST_ROOT / WAWONA_WAYPIPE_GUEST / WWNP_WAYPIPE_BIN
#   WAWONA_CONTAINER_IMAGE   (default: docker.io/library/debian:bookworm-slim)
#   WAWONA_CONTAINER_MEMORY  (default: 4096 MiB)
#   WAWONA_CONTAINER_FS_SIZE (default: 12288 MiB; apt + firefox-esr)
#   WAWONA_CONTAINER_VSOCK   (default: 1042)
#   WAWONA_CONTAINER_ID      (default: wawona-firefox-<uid>)
#   WAWONA_WAYPIPE_NO_GPU    (default: 1; SHM-safe until guest-root Vulkan ready)
#   WAWONA_CONTAINERS_FLAKE  (default: <repo>/../wwn-containers)
#
# Companion notes: scripts/macos-container-firefox-wayland.md
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
UID_N="$(id -u)"
MODE="run"

while [[ $# -gt 0 ]]; do
  case "$1" in
    -h|--help|help)
      # Header comments only (stop before set -euo).
      awk 'NR==1{next} /^set -euo pipefail/{exit} {print}' "$0"
      exit 0
      ;;
    --check|check)
      MODE="check"
      shift
      ;;
    --cleanup|cleanup)
      MODE="cleanup"
      shift
      ;;
    --)
      shift
      break
      ;;
    -*)
      echo "macos-container-firefox-wayland: unknown flag: $1" >&2
      echo "Try --help" >&2
      exit 2
      ;;
    *)
      echo "macos-container-firefox-wayland: unexpected arg: $1 (use --help)" >&2
      exit 2
      ;;
  esac
done

die() { echo "macos-container-firefox-wayland: FAIL: $*" >&2; exit 1; }
warn() { echo "macos-container-firefox-wayland: $*" >&2; }
ok() { echo "macos-container-firefox-wayland: $*"; }

# xtask util::socket_accepts: UnixStream::connect succeeds (not test -S alone).
socket_accepts() {
  # macOS nc: UNIX connect; stdin closed so client exits after handshake attempt.
  nc -U "$1" </dev/null >/dev/null 2>&1
}

RUNTIME="${WAWONA_RUNTIME:-${XDG_RUNTIME_DIR:-/tmp/wawona-${UID_N}}}"
DISPLAY_NAME="${WAYLAND_DISPLAY:-wayland-0}"
SOCKET="${RUNTIME}/${DISPLAY_NAME}"
KERNEL="${WAWONA_VM_KERNEL:-${HOME}/Library/Application Support/com.apple.container/kernels/default.kernel-arm64}"
IMAGE="${WAWONA_CONTAINER_IMAGE:-docker.io/library/debian:bookworm-slim}"
MEM_MIB="${WAWONA_CONTAINER_MEMORY:-4096}"
FS_MIB="${WAWONA_CONTAINER_FS_SIZE:-12288}"
VSOCK="${WAWONA_CONTAINER_VSOCK:-1042}"
CID="${WAWONA_CONTAINER_ID:-wawona-firefox-${UID_N}}"
CONTAINERS_FLAKE="${WAWONA_CONTAINERS_FLAKE:-${ROOT}/../wwn-containers}"
export WAWONA_WAYPIPE_NO_GPU="${WAWONA_WAYPIPE_NO_GPU:-1}"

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

apiserver_up() {
  if command -v container >/dev/null 2>&1; then
    container system status >/dev/null 2>&1 && return 0
  fi
  if [[ -S "${HOME}/Library/Application Support/com.apple.container/apiserver.sock" ]]; then
    return 0
  fi
  # Older layouts still report via CLI only.
  return 1
}

print_alt_colima() {
  cat >&2 <<'EOF'

Closest working alternative already in-repo (catalog / Appium, NOT Apple
Containerization): Colima Linux guest + waypipe SSH with:

  env MOZ_ENABLE_WAYLAND=1 QT_QPA_PLATFORM=wayland firefox

See xtask/src/appium/host.rs (firefox_wayland) and
scripts/appium/launch-wayland-client.sh when present. That path is labeled
catalog lab only; product macOS containers stay on wwn-containerd.
EOF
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
EOF
  print_alt_colima
}

check_prereqs() {
  local soft="${1:-0}"
  local failed=0

  if [[ "$(uname -s)" != "Darwin" ]]; then
    warn "Darwin required (Apple Containerization is macOS-only)."
    failed=1
  fi
  if [[ "$(uname -m)" != "arm64" ]]; then
    warn "arm64 expected (Apple silicon). Uname=$(uname -m)."
    failed=1
  fi

  # Match lab macos-runtime / xtask util::socket_accepts: inode alone is not enough
  # (stale wayland-0 yields ECONNREFUSED while test -S still passes).
  if [[ ! -S "${SOCKET}" ]]; then
    warn "compositor socket missing at ${SOCKET}"
    warn "  Start Wawona tip first (cargo xtask tip macos / open tip Wawona.app)."
    failed=1
  elif ! socket_accepts "${SOCKET}"; then
    warn "compositor socket present but not accepting at ${SOCKET} (stale inode?)"
    warn "  Clear ${RUNTIME}/{wayland-0,wayland-0.lock,compositor-host.lock} and restart tip --compositor-host."
    failed=1
  else
    ok "wayland socket accepting (${SOCKET})"
  fi

  if ! apiserver_up; then
    warn "Apple container apiserver not running."
    warn "  Fix: container system start"
    warn "  (stock /usr/local/bin/container; Wawona uses its apiserver + kernel)."
    failed=1
  else
    ok "container apiserver OK"
  fi

  if [[ ! -e "${KERNEL}" ]]; then
    warn "kernel missing: ${KERNEL}"
    warn "  Install Apple container tools so default.kernel-arm64 exists."
    failed=1
  else
    ok "kernel OK (${KERNEL})"
  fi

  if ! WCD="$(resolve_containerd)"; then
    warn "wwn-containerd not found."
    warn "  Set WAWONA_CONTAINERD or nix build path:${CONTAINERS_FLAKE}#wwn-containerd"
    warn "  Stock Apple 'container' CLI lacks --wayland-vsock-port / waypipe flags."
    failed=1
  else
    ok "wwn-containerd OK (${WCD})"
  fi

  if ! GUEST_ROOT="$(resolve_guest_root)"; then
    warn "waypipe-guest-root missing (need bin/waypipe under the root)."
    print_guest_root_hint
    failed=1
  else
    ok "guest-root OK (${GUEST_ROOT})"
  fi

  if ! HOST_WP="$(resolve_host_waypipe)"; then
    warn "host waypipe missing (SplitFD / waypipe-fds)."
    warn "  Set WWNP_WAYPIPE_BIN or use tip Resources/bin/waypipe."
    failed=1
  else
    ok "host waypipe OK (${HOST_WP})"
  fi

  # Honest product note: prebaked desktop OCI has no Firefox.
  if [[ "${IMAGE}" == *wawona-container-desktop* ]]; then
    warn "image ${IMAGE} has no Firefox (flower/sway/hyprland/foot only)."
    warn "  Default for this script is debian:bookworm-slim + apt firefox-esr."
    failed=1
  else
    ok "image ${IMAGE} (Firefox via apt firefox-esr on first run)"
  fi

  if [[ "${failed}" -ne 0 ]]; then
    if [[ "${soft}" == "1" ]]; then
      return 1
    fi
    die "preconditions failed (see messages above)."
  fi
  return 0
}

guest_shell_cmd() {
  # waypipe server -- <cmd> injects WAYLAND_SOCKET. Only drop X11 DISPLAY.
  # Debian firefox-esr wrapper errors on empty DISPLAY+WAYLAND_DISPLAY and
  # does not look at WAYLAND_SOCKET; set a placeholder WAYLAND_DISPLAY so the
  # stub passes. libwayland still prefers WAYLAND_SOCKET for the real connect.
  # Guest /bin/sh is dash: use [ not [[.
  cat <<'EOS'
set -e
export DEBIAN_FRONTEND=noninteractive
unset DISPLAY || true
export MOZ_ENABLE_WAYLAND=1
export GDK_BACKEND=wayland
export QT_QPA_PLATFORM=wayland
if ! command -v firefox >/dev/null 2>&1 && ! command -v firefox-esr >/dev/null 2>&1; then
  echo "macos-container-firefox-wayland: installing firefox-esr (first run)..." >&2
  apt-get update -qq
  apt-get install -y -qq firefox-esr ca-certificates fonts-dejavu-core
fi
if [ -z "${WAYLAND_SOCKET-}" ] && [ -z "${WAYLAND_DISPLAY-}" ]; then
  echo "macos-container-firefox-wayland: FAIL: no WAYLAND_SOCKET/WAYLAND_DISPLAY (waypipe server wrap missing?)" >&2
  exit 1
fi
# Satisfy debian firefox stub; keep WAYLAND_SOCKET as the real connection.
if [ -z "${WAYLAND_DISPLAY-}" ]; then
  export WAYLAND_DISPLAY=wayland-0
fi
echo "macos-container-firefox-wayland: wayland env WAYLAND_SOCKET=${WAYLAND_SOCKET-} WAYLAND_DISPLAY=${WAYLAND_DISPLAY-} GDK_BACKEND=$GDK_BACKEND" >&2
if command -v firefox >/dev/null 2>&1; then
  exec firefox --no-remote about:blank
fi
exec firefox-esr --no-remote about:blank
EOS
}

do_cleanup() {
  warn "stopping leftover processes for id=${CID} (best-effort)"
  pkill -f "wwn-containerd.*--id ${CID}" 2>/dev/null || true
  pkill -f "wwn-containerd.*${CID}" 2>/dev/null || true
  ok "cleanup requested for ${CID}"
}

case "${MODE}" in
  check)
    if check_prereqs 1; then
      ok "CHECK PASS (ready to run)"
      exit 0
    fi
    warn "CHECK FAIL"
    exit 1
    ;;
  cleanup)
    do_cleanup
    exit 0
    ;;
  run)
    check_prereqs 0
    WCD="$(resolve_containerd)"
    GUEST_ROOT="$(resolve_guest_root)"
    HOST_WP="$(resolve_host_waypipe)"
    GUEST_BIN="${WAWONA_WAYPIPE_GUEST:-${GUEST_ROOT}/bin/waypipe}"
    [[ -x "${GUEST_BIN}" ]] || die "guest waypipe not executable: ${GUEST_BIN}"

    export XDG_RUNTIME_DIR="${RUNTIME}"
    export WAYLAND_DISPLAY="${DISPLAY_NAME}"
    export WWNP_WAYPIPE_BIN="${HOST_WP}"
    export WAWONA_WAYPIPE_GUEST="${GUEST_BIN}"
    export WAWONA_WAYPIPE_GUEST_ROOT="${GUEST_ROOT}"

    ok "containerd=${WCD}"
    ok "guest-root=${GUEST_ROOT} host-waypipe=${HOST_WP}"
    ok "image=${IMAGE} id=${CID} mem=${MEM_MIB} vsock=${VSOCK}"
    ok "PASS looks like: Firefox window on Wawona Present (Wayland), not X11."

    # Attach a PTY so guest stdout (apt progress) is visible when interactive.
    # Under nohup/closed stdin, script(1) delivers ^D and closes guest stdin
    # (vminitd closes TerminalIO), so run containerd directly.
    run_argv=(
      "${WCD}" run
      --kernel "${KERNEL}"
      --id "${CID}"
      -m "${MEM_MIB}"
      --fs-size "${FS_MIB}"
      --wayland-vsock-port "${VSOCK}"
      --waypipe-guest-bin "${GUEST_BIN}"
      --waypipe-guest-root "${GUEST_ROOT}"
      -i "${IMAGE}"
      /bin/sh -c "$(guest_shell_cmd)"
    )
    if [[ -t 0 ]]; then
      exec script -q /dev/null "${run_argv[@]}"
    else
      exec "${run_argv[@]}"
    fi
    ;;
  *)
    die "internal: bad mode ${MODE}"
    ;;
esac
