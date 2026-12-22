#!/usr/bin/env bash
# macOS host-Wayland CI: deps mirror + Exact tip exports for gate bridge.
set -euo pipefail
REPO="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$REPO"

if [[ -z "${EXACT_ROOT:-}" ]]; then
  for candidate in "${GITHUB_WORKSPACE:-}/exact" "$REPO/exact" "$REPO/../exact"; do
  if [[ -n "$candidate" && -f "$candidate/scripts/exact.mjs" ]]; then
      export EXACT_ROOT="$candidate"
      break
    fi
  done
fi
if [[ -z "${EXACT_ROOT:-}" || ! -d "$EXACT_ROOT" ]]; then
  echo "FAIL: set EXACT_ROOT or checkout Wawona/exact beside the repo" >&2
  exit 1
fi

if ! command -v bun >/dev/null; then
  echo "FAIL: bun required (oven-sh/setup-bun in CI)" >&2
  exit 1
fi

cpus="$(sysctl -n hw.ncpu 2>/dev/null || echo 4)"
jobs=$((cpus / 2))
[[ "$jobs" -lt 1 ]] && jobs=1
export CARGO_BUILD_JOBS="$jobs"

echo "[ci-tip] EXACT_ROOT=$EXACT_ROOT jobs=$jobs"
# Reconstruct the slice from deps.sources.toml. The lock nar is a laptop
# proof and is not a GHCR blob.
cargo xtask deps get macosx --build
eval "$(cargo xtask tip macos --no-launch)"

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