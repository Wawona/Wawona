#!/usr/bin/env bash
# macOS host-Wayland CI: deps mirror + Exact tip exports for gate bridge.
set -euo pipefail
REPO="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$REPO"

if [[ -z "${EXACT_ROOT:-}" ]]; then
  for candidate in "${GITHUB_WORKSPACE:-}/exact" "$REPO/exact" "$REPO/../exact"; do
  if [[ -n "$candidate" && -f "$candidate/cli/Cargo.toml" ]]; then
      export EXACT_ROOT="$candidate"
      break
    fi
  done
fi
if [[ -z "${EXACT_ROOT:-}" || ! -d "$EXACT_ROOT" ]]; then
  echo "FAIL: set EXACT_ROOT or checkout Wawona/exact beside the repo" >&2
  exit 1
fi

# Verify the immutable real product and framework before native dependency work.
pin="$(cargo xtask exact-source-pin)"
[[ "$pin" =~ ^[0-9a-f]{40}$ ]]
[[ "$(git -C "$EXACT_ROOT" rev-parse HEAD)" = "$pin" ]] || {
  echo "FAIL: Exact checkout does not match the Wawona product pin $pin" >&2
  exit 1
}

cpus="$(sysctl -n hw.ncpu 2>/dev/null || echo 4)"
jobs=$((cpus / 2))
[[ "$jobs" -lt 1 ]] && jobs=1
export CARGO_BUILD_JOBS="$jobs"

echo "[ci-tip] EXACT_ROOT=$EXACT_ROOT jobs=$jobs"
# Reconstruct the slice from deps.sources.toml. The lock nar is a laptop
# proof and is not a GHCR blob.
cargo xtask deps get macosx --build
exports="$(cargo xtask tip macos --no-launch --rebuild)"
# Never evaluate build stdout (the Exact CLI emits JSON diagnostics). Only
# import the fixed data fields the tip command reports on successful exit.
unset WAWONA_APP_PATH WAWONA_TIP_ROOT XDG_RUNTIME_DIR
while IFS= read -r line; do
  case "$line" in
    'export WAWONA_APP_PATH='*) export WAWONA_APP_PATH="${line#*=}" ;;
    'export WAWONA_TIP_ROOT='*) export WAWONA_TIP_ROOT="${line#*=}" ;;
    'export XDG_RUNTIME_DIR='*) export XDG_RUNTIME_DIR="${line#*=}" ;;
  esac
done <<< "$exports"
[[ -n "${WAWONA_TIP_ROOT:-}" && -n "${XDG_RUNTIME_DIR:-}" && "${WAWONA_APP_PATH:-}" = "$WAWONA_TIP_ROOT/Wawona.app" ]] || {
  echo "FAIL: native tip did not report its expected product/runtime paths" >&2
  exit 1
}

[[ -d "${WAWONA_APP_PATH:-}" ]] || {
  echo "FAIL: tip did not produce WAWONA_APP_PATH" >&2
  exit 1
}
test -x "${WAWONA_APP_PATH}/Contents/MacOS/Wawona" || {
  echo "FAIL: tip binary missing under $WAWONA_APP_PATH" >&2
  exit 1
}

if [[ -n "${GITHUB_ENV:-}" ]]; then
  {
    echo "EXACT_ROOT=$EXACT_ROOT"
    echo "WAWONA_APP_PATH=$WAWONA_APP_PATH"
    echo "WAWONA_TIP_ROOT=${WAWONA_TIP_ROOT:-}"
    echo "XDG_RUNTIME_DIR=${XDG_RUNTIME_DIR:-}"
    echo "CARGO_BUILD_JOBS=$jobs"
  } >>"$GITHUB_ENV"
fi

echo "[ci-tip] ok $WAWONA_APP_PATH"