#!/usr/bin/env bash
# macOS Apple Containerization: Firefox as a Wayland client into Wawona.
#
# Boots a Linux guest via wwn-containerd (Containerization.framework), injects
# guest waypipe over vsock, and runs Firefox with MOZ_ENABLE_WAYLAND=1 so the
# window appears on Wawona Present (iland). Not UTM/QEMU. Not Colima catalog.
#
# First-boot apt must NOT share the waypipe oneshot session: host waypipe
# connects immediately, then exits while apt still runs (HUP / no title). This
# script provisions a local image with firefox-esr first (no waypipe), saves an
# OCI layout for wwn-containerd --image-archive (short tags are invalid domains
# for -i), then starts the waypipe client path only after the binary exists.
#
# Usage:
#   scripts/macos-container-firefox-wayland.sh --help
#   scripts/macos-container-firefox-wayland.sh --check      # preconditions only
#   scripts/macos-container-firefox-wayland.sh --provision  # build + save OCI layout
#   scripts/macos-container-firefox-wayland.sh              # provision if needed, run
#   scripts/macos-container-firefox-wayland.sh --cleanup    # stop leftover id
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
#   WAWONA_CONTAINER_IMAGE   (explicit -i ref; skips archive reuse)
#   WAWONA_FIREFOX_IMAGE     (default: wawona-firefox-esr:bookworm; Apple store tag)
#   WAWONA_FIREFOX_OCI_LAYOUT (default: /tmp/wawona-firefox-esr-oci/layout)
#   WAWONA_CONTAINER_BASE_IMAGE (default: docker.io/library/debian:bookworm-slim)
#   WAWONA_CONTAINER_MEMORY  (default: 4096 MiB)
#   WAWONA_CONTAINER_FS_SIZE (default: 12288 MiB; apt + firefox-esr)
#   WAWONA_CONTAINER_VSOCK   (default: 1042)
#   WAWONA_CONTAINER_ID      (default: wawona-firefox-<uid>)
#   WAWONA_FIREFOX_APT_BUDGET_SEC (default: 1200; provision / fallback apt)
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
    --provision|provision)
      MODE="provision"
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
BASE_IMAGE="${WAWONA_CONTAINER_BASE_IMAGE:-docker.io/library/debian:bookworm-slim}"
FIREFOX_IMAGE="${WAWONA_FIREFOX_IMAGE:-wawona-firefox-esr:bookworm}"
OCI_LAYOUT="${WAWONA_FIREFOX_OCI_LAYOUT:-/tmp/wawona-firefox-esr-oci/layout}"
# Explicit WAWONA_CONTAINER_IMAGE uses -i; otherwise prefer --image-archive.
IMAGE="${WAWONA_CONTAINER_IMAGE:-}"
IMAGE_ARCHIVE=""
MEM_MIB="${WAWONA_CONTAINER_MEMORY:-4096}"
FS_MIB="${WAWONA_CONTAINER_FS_SIZE:-12288}"
VSOCK="${WAWONA_CONTAINER_VSOCK:-1042}"
CID="${WAWONA_CONTAINER_ID:-wawona-firefox-${UID_N}}"
APT_BUDGET_SEC="${WAWONA_FIREFOX_APT_BUDGET_SEC:-1200}"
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
  return 1
}

# True when Apple container image store already has name:tag.
local_image_present() {
  local ref="$1"
  local name="${ref%%:*}"
  local tag="latest"
  if [[ "${ref}" == *:* ]]; then
    tag="${ref#*:}"
  fi
  # docker.io/library/foo:tag lists as NAME=foo TAG=tag
  if [[ "${name}" == */* ]]; then
    name="${name##*/}"
  fi
  command -v container >/dev/null 2>&1 || return 1
  container image ls 2>/dev/null | awk -v n="${name}" -v t="${tag}" '
    NR > 1 && $1 == n && $2 == t { found = 1 }
    END { exit !found }
  '
}

oci_layout_ready() {
  [[ -f "${OCI_LAYOUT}/oci-layout" && -f "${OCI_LAYOUT}/index.json" ]]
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

# Save Apple store image to OCI layout for wwn-containerd --image-archive.
# Short tags like wawona-firefox-esr:bookworm fail -i ("invalid domain");
# docker.io/library/... tries hub pull. Archive is the local-run path.
save_firefox_oci_layout() {
  command -v container >/dev/null 2>&1 || die "Apple 'container' CLI required to save OCI layout"
  local_image_present "${FIREFOX_IMAGE}" \
    || die "cannot save OCI layout: ${FIREFOX_IMAGE} missing (run --provision)"

  local parent tar
  parent="$(dirname "${OCI_LAYOUT}")"
  tar="${parent}/firefox.tar"
  mkdir -p "${parent}"
  rm -rf "${OCI_LAYOUT}" "${tar}"
  mkdir -p "${OCI_LAYOUT}"

  warn "saving ${FIREFOX_IMAGE} -> ${tar} then ${OCI_LAYOUT}"
  container image save "${FIREFOX_IMAGE}" -o "${tar}" \
    || die "container image save failed"
  tar -xf "${tar}" -C "${OCI_LAYOUT}" \
    || die "untar of ${tar} failed"
  oci_layout_ready || die "OCI layout incomplete at ${OCI_LAYOUT}"
  ok "OCI layout ready (${OCI_LAYOUT})"
}

# Build local FIREFOX_IMAGE with apt (no waypipe), then save OCI layout.
provision_firefox_image() {
  command -v container >/dev/null 2>&1 || die "Apple 'container' CLI required to provision ${FIREFOX_IMAGE}"
  apiserver_up || die "container apiserver not running (container system start)"

  if ! local_image_present "${FIREFOX_IMAGE}"; then
    warn "provisioning ${FIREFOX_IMAGE} from ${BASE_IMAGE} (apt, no waypipe, budget ${APT_BUDGET_SEC}s)"
    container builder start >/dev/null 2>&1 || true

    local tmp
    tmp="$(mktemp -d "${TMPDIR:-/tmp}/wawona-firefox-provision.XXXXXX")"
    # shellcheck disable=SC2064
    trap "rm -rf '${tmp}'" RETURN

    cat >"${tmp}/Containerfile" <<EOF
FROM ${BASE_IMAGE}
ENV DEBIAN_FRONTEND=noninteractive
# Visible apt progress on provision (not -qq); keep stderr for smoke triage.
RUN set -eux; \\
    apt-get update; \\
    apt-get install -y --no-install-recommends \\
      firefox-esr ca-certificates fonts-dejavu-core; \\
    command -v firefox-esr >/dev/null; \\
    rm -rf /var/lib/apt/lists/*
EOF

    local build_log="${tmp}/build.log"
    (
      container build \
        -t "${FIREFOX_IMAGE}" \
        -f "${tmp}/Containerfile" \
        -m "${MEM_MIB}MB" \
        --cpus 4 \
        --progress plain \
        "${tmp}"
    ) >"${build_log}" 2>&1 &
    local build_pid=$!
    local waited=0
    while kill -0 "${build_pid}" 2>/dev/null; do
      if [[ "${waited}" -ge "${APT_BUDGET_SEC}" ]]; then
        kill "${build_pid}" 2>/dev/null || true
        wait "${build_pid}" 2>/dev/null || true
        warn "provision build log (tail):"
        tail -n 80 "${build_log}" >&2 || true
        die "provision exceeded ${APT_BUDGET_SEC}s (see build log above)"
      fi
      sleep 5
      waited=$((waited + 5))
      if (( waited % 60 == 0 )); then
        warn "provision still running t=${waited}s last=$(tail -n 1 "${build_log}" 2>/dev/null | tr -cd '[:print:]' | cut -c1-120)"
      fi
    done
    if ! wait "${build_pid}"; then
      warn "provision build failed; log:"
      tail -n 120 "${build_log}" >&2 || true
      die "container build of ${FIREFOX_IMAGE} failed"
    fi
    local_image_present "${FIREFOX_IMAGE}" \
      || die "build finished but ${FIREFOX_IMAGE} not in container image ls"
    ok "provisioned ${FIREFOX_IMAGE}"
  else
    ok "local image already present: ${FIREFOX_IMAGE}"
  fi

  if oci_layout_ready; then
    ok "OCI layout already present: ${OCI_LAYOUT}"
  else
    save_firefox_oci_layout
  fi
}

# Prefer OCI layout for wwn-containerd; fall back to -i only when explicitly set.
ensure_run_image() {
  if [[ -n "${WAWONA_CONTAINER_IMAGE:-}" ]]; then
    IMAGE="${WAWONA_CONTAINER_IMAGE}"
    IMAGE_ARCHIVE=""
    ok "using explicit WAWONA_CONTAINER_IMAGE=${IMAGE}"
    return 0
  fi
  if oci_layout_ready; then
    IMAGE_ARCHIVE="${OCI_LAYOUT}"
    IMAGE=""
    ok "reusing OCI layout ${OCI_LAYOUT} (firefox already installed)"
    return 0
  fi
  provision_firefox_image
  oci_layout_ready || die "provision finished but OCI layout missing at ${OCI_LAYOUT}"
  IMAGE_ARCHIVE="${OCI_LAYOUT}"
  IMAGE=""
}

check_prereqs() {
  local soft="${1:-0}"
  local need_wayland="${2:-1}"
  local failed=0

  if [[ "$(uname -s)" != "Darwin" ]]; then
    warn "Darwin required (Apple Containerization is macOS-only)."
    failed=1
  fi
  if [[ "$(uname -m)" != "arm64" ]]; then
    warn "arm64 expected (Apple silicon). Uname=$(uname -m)."
    failed=1
  fi

  if [[ "${need_wayland}" == "1" ]]; then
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
  else
    ok "wayland socket check skipped (provision-only)"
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

  if [[ "${need_wayland}" == "1" ]]; then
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
  fi

  if oci_layout_ready; then
    ok "OCI layout present (${OCI_LAYOUT})"
  elif local_image_present "${FIREFOX_IMAGE}"; then
    ok "local ${FIREFOX_IMAGE} present (will save OCI layout on run/provision)"
  else
    ok "image plan: provision ${FIREFOX_IMAGE} from ${BASE_IMAGE}, save OCI, then waypipe"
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
  # Prefer real firefox-esr ELF (/usr/lib/...), not /usr/bin/firefox stub.
  # Firefox still needs WAYLAND_DISPLAY set to start; libwayland uses
  # WAYLAND_SOCKET fd for the connect. Guest /bin/sh is dash: use [ not [[.
  local budget="${APT_BUDGET_SEC}"
  cat <<EOS
set -e
export DEBIAN_FRONTEND=noninteractive
unset DISPLAY || true
export MOZ_ENABLE_WAYLAND=1
export MOZ_FORCE_DISABLE_E10S=1
export MOZ_DISABLE_CONTENT_SANDBOX=1
export GDK_BACKEND=wayland
export QT_QPA_PLATFORM=wayland
APT_BUDGET=${budget}
have_ff() {
  [ -x /usr/lib/firefox-esr/firefox-esr ] \\
    || command -v firefox-esr >/dev/null 2>&1 \\
    || command -v firefox >/dev/null 2>&1
}
pick_ff() {
  if [ -x /usr/lib/firefox-esr/firefox-esr ]; then
    echo /usr/lib/firefox-esr/firefox-esr
    return 0
  fi
  if command -v firefox-esr >/dev/null 2>&1; then
    command -v firefox-esr
    return 0
  fi
  command -v firefox
}
if ! have_ff; then
  echo "macos-container-firefox-wayland: WARN: firefox missing in image; fallback apt (budget \${APT_BUDGET}s, stderr kept)" >&2
  echo "macos-container-firefox-wayland: apt-get update..." >&2
  apt-get update >&2
  echo "macos-container-firefox-wayland: apt-get install firefox-esr..." >&2
  apt-get install -y --no-install-recommends firefox-esr ca-certificates fonts-dejavu-core >&2
fi
WAITED=0
while ! have_ff; do
  if [ "\$WAITED" -ge "\$APT_BUDGET" ]; then
    echo "macos-container-firefox-wayland: FAIL: firefox-esr still missing after \${APT_BUDGET}s" >&2
    exit 1
  fi
  echo "macos-container-firefox-wayland: waiting for firefox binary t=\${WAITED}s" >&2
  sleep 5
  WAITED=\$((WAITED + 5))
done
FF_BIN=\$(pick_ff)
echo "macos-container-firefox-wayland: FIREFOX_BINARY_READY \${FF_BIN}" >&2
if [ -z "\${WAYLAND_SOCKET-}" ] && [ -z "\${WAYLAND_DISPLAY-}" ]; then
  echo "macos-container-firefox-wayland: FAIL: no WAYLAND_SOCKET/WAYLAND_DISPLAY (waypipe server wrap missing?)" >&2
  exit 1
fi
# waypipe --oneshot injects WAYLAND_SOCKET (fd) only; XDG_RUNTIME_DIR has no
# named wayland-0. Gecko still wants DISPLAY or WAYLAND_DISPLAY ("no DISPLAY
# environment variable specified"). If WAYLAND_DISPLAY=wayland-0, the Wayland
# Proxy opens that missing path. Prefer the fd: unset WAYLAND_DISPLAY and set
# DISPLAY=:99 as a stub; GDK_BACKEND=wayland + MOZ_ENABLE_WAYLAND use the fd.
if [ -n "\${WAYLAND_SOCKET-}" ]; then
  unset WAYLAND_DISPLAY || true
  if [ -z "\${DISPLAY-}" ]; then
    export DISPLAY=:99
  fi
elif [ -z "\${WAYLAND_DISPLAY-}" ]; then
  export WAYLAND_DISPLAY=wayland-0
fi
echo "macos-container-firefox-wayland: wayland env WAYLAND_SOCKET=\${WAYLAND_SOCKET-} WAYLAND_DISPLAY=\${WAYLAND_DISPLAY-} DISPLAY=\${DISPLAY-} GDK_BACKEND=\$GDK_BACKEND" >&2
# Minimal profile: disable e10s so a child Wayland Proxy is less likely to
# reopen a named WAYLAND_DISPLAY path; keep SHM path simple.
mkdir -p /tmp/wawona-ff-profile
printf '%s\n' \
  'user_pref("browser.tabs.remote.autostart", false);' \
  'user_pref("browser.tabs.remote.autostart.2", false);' \
  'user_pref("layers.acceleration.disabled", true);' \
  >/tmp/wawona-ff-profile/user.js
exec "\${FF_BIN}" -profile /tmp/wawona-ff-profile --no-remote about:blank
EOS
}

do_cleanup() {
  warn "stopping leftover processes for id=${CID} (best-effort)"
  pkill -f "wwn-containerd.*--id ${CID}" 2>/dev/null || true
  pkill -f "wwn-containerd.*${CID}" 2>/dev/null || true
  ok "cleanup requested for ${CID}"
}

# Run argv under a PTY. Interactive: plain script. Nohup: sleep|script keeps
# stdin open so script does not deliver ^D (which closes vminitd TerminalIO).
exec_containerd_run() {
  if [[ -t 0 ]]; then
    exec script -q /dev/null "$@"
  fi
  # Pipeline (not exec): sleep holds the write end until script/container exits.
  sleep 86400 | script -q /dev/null "$@"
  exit $?
}

case "${MODE}" in
  check)
    if check_prereqs 1 1; then
      ok "CHECK PASS (ready to run)"
      exit 0
    fi
    warn "CHECK FAIL"
    exit 1
    ;;
  provision)
    check_prereqs 0 0
    provision_firefox_image
    ok "PROVISION PASS (${FIREFOX_IMAGE} + ${OCI_LAYOUT})"
    exit 0
    ;;
  cleanup)
    do_cleanup
    exit 0
    ;;
  run)
    check_prereqs 0 1
    ensure_run_image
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
    if [[ -n "${IMAGE_ARCHIVE}" ]]; then
      ok "image-archive=${IMAGE_ARCHIVE} id=${CID} mem=${MEM_MIB} vsock=${VSOCK}"
    else
      ok "image=${IMAGE} id=${CID} mem=${MEM_MIB} vsock=${VSOCK}"
    fi
    ok "PASS looks like: Firefox window on Wawona Present (Wayland), not X11."
    ok "starting waypipe path only after FIREFOX_BINARY_READY in guest"

    run_argv=(
      "${WCD}" run
      --kernel "${KERNEL}"
      --id "${CID}"
      -m "${MEM_MIB}"
      --fs-size "${FS_MIB}"
      --wayland-vsock-port "${VSOCK}"
      --waypipe-guest-bin "${GUEST_BIN}"
      --waypipe-guest-root "${GUEST_ROOT}"
    )
    if [[ -n "${IMAGE_ARCHIVE}" ]]; then
      run_argv+=(--image-archive "${IMAGE_ARCHIVE}")
    else
      run_argv+=(-i "${IMAGE}")
    fi
    run_argv+=(/bin/sh -c "$(guest_shell_cmd)")
    exec_containerd_run "${run_argv[@]}"
    ;;
  *)
    die "internal: bad mode ${MODE}"
    ;;
esac
