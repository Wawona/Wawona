#!/usr/bin/env bash
# Native product proof. Each invocation owns its output and handshake directory.
set -euo pipefail

if [ "$#" -ne 5 ]; then
  echo 'usage: run_ios_xcuitest.sh <SIMULATOR_UDID> <PREFIX> <Wawona.app> <test.xcodeproj> <output-parent>' >&2
  exit 2
fi
UDID=$1 PREFIX=$2
case "$PREFIX" in ''|*[!a-zA-Z0-9_-]*) echo 'invalid screenshot prefix' >&2; exit 2;; esac
case "$UDID" in ''|*[!a-zA-Z0-9-]*) echo 'invalid simulator UDID' >&2; exit 2;; esac
[ -d "$3" ] && [ -d "$4" ] && [ -d "$5" ] || { echo 'app, project and output parent must exist' >&2; exit 2; }
APP=$(cd "$3" && pwd -P)
PROJECT=$(cd "$4" && pwd -P)
BASE=$(cd "$5" && pwd -P)
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd -P)
CLIENT_TARGET=${CARGO_TARGET_DIR:-"$ROOT/xtask/target"}
case "$CLIENT_TARGET" in /*) ;; *) CLIENT_TARGET="$PWD/$CLIENT_TARGET";; esac
BUILT_CLIENT="$CLIENT_TARGET/debug/wwn-shm-handshake"
BUNDLE_ID=com.aspauldingcode.wawona.exact
umask 077
OUT_DIR=$(mktemp -d "$BASE/${PREFIX}-proof.XXXXXXXX")
SYNC_DIR="$OUT_DIR/sync"
CLIENT="$OUT_DIR/wwn-shm-handshake"
mkdir "$SYNC_DIR"
echo "[$PREFIX] OUTPUT=$OUT_DIR"

WATCH_PID= TEST_PID=
stop_child() {
  local pid=$1 attempts=20
  [ -n "$pid" ] || return 0
  if kill -0 "$pid" 2>/dev/null; then
    kill "$pid" 2>/dev/null || :
    while [ "$attempts" -gt 0 ] && kill -0 "$pid" 2>/dev/null; do
      attempts=$((attempts - 1)); sleep 0.1
    done
    if kill -0 "$pid" 2>/dev/null; then kill -KILL "$pid" 2>/dev/null || :; fi
  fi
  wait "$pid" 2>/dev/null || : # cleanup only, not a proof result
}
cleanup() {
  local rc=$?
  trap - EXIT
  for pid in "$WATCH_PID" "$TEST_PID"; do
    stop_child "$pid"
  done
  exit "$rc"
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
fail() { echo "[$PREFIX] FAIL: $*" >&2; exit 1; }

xcrun simctl ui "$UDID" appearance dark
xcrun simctl install "$UDID" "$APP"
DATA=$(xcrun simctl get_app_container "$UDID" "$BUNDLE_ID" data)
[ -d "$DATA" ] || fail 'app data container not found'
MARKER="$DATA/tmp/wawona-active-socket.txt"
# Do not remove somebody else's marker or active session. A stale marker is
# a real environmental failure; choose a clean simulator before rerunning.
[ ! -e "$MARKER" ] && [ ! -L "$MARKER" ] || fail 'pre-existing socket marker; refusing stale or active session'

# Rebuild the repository-owned test client before running proof. Cargo reuses
# cached objects and resolves only the committed xtask lockfile.
client_build=(cargo build --locked --manifest-path "$ROOT/xtask/Cargo.toml" --bin wwn-shm-handshake --target-dir "$CLIENT_TARGET")
printf 'EXECUTION_PRODUCT_CHECKOUT=%q\nCLIENT_BUILD_CWD=%q\nOWNED_PROOF_DIR=%q\n' "$ROOT" "$ROOT" "$OUT_DIR"
printf 'CLIENT_SOURCE=%q\nCLIENT_MANIFEST=%q\nCLIENT_LOCK=%q\n' "$ROOT/xtask/src/bin/wwn-shm-handshake.rs" "$ROOT/xtask/Cargo.toml" "$ROOT/xtask/Cargo.lock"
printf 'CLIENT_BUILD_ARGV'; printf ' %q' "${client_build[@]}"; printf '\n'
if ! (cd "$ROOT" && "${client_build[@]}") > "$OUT_DIR/client-build.log" 2>&1; then
  cat "$OUT_DIR/client-build.log" >&2
  fail 'Rust handshake client build failed'
fi
[ -x "$BUILT_CLIENT" ] || fail 'Rust handshake client executable missing'
# Capture once into the owned proof directory; execute only this immutable copy.
cp "$BUILT_CLIENT" "$CLIENT"
[ -x "$CLIENT" ] || fail 'captured Rust client not executable'
CLIENT_SHA256=$(shasum -a 256 "$CLIENT" | awk '{print $1}')
printf '%s  %s\n' "$CLIENT_SHA256" "wwn-shm-handshake" > "$OUT_DIR/client-executable.sha256"
printf 'CLIENT_BUILD_EXIT=0 CLIENT_SHA256=%s\n' "$CLIENT_SHA256"
shasum -a 256 "$OUT_DIR/client-build.log"
verify_client() {
  [ "$(shasum -a 256 "$CLIENT" | awk '{print $1}')" = "$CLIENT_SHA256" ] || fail 'captured Rust client changed'
}

wait_marker() {
  local path=$1 count=$2
  while [ "$count" -gt 0 ]; do
    [ ! -L "$path" ] || fail "symlink marker: $path"
    [ ! -f "$path" ] || return 0
    count=$((count - 1)); sleep 0.25
  done
  fail "timeout waiting for $path"
}
read_socket() {
  wait_marker "$MARKER" 120
  local path
  [ "$(wc -c < "$MARKER")" -le 1024 ] || fail 'oversized socket marker'
  path=$(cat "$MARKER")
  case "$path" in /tmp/wwn*/wayland-0|/private/tmp/wwn*/wayland-0) ;; *) fail 'unexpected runtime socket path';; esac
  # Reject malformed paths, symlinks and non-sockets. Client additionally
  # verifies owner and private directory before connecting.
  case "$path" in *[!a-zA-Z0-9_./-]*|*/../*|*/./*) fail 'invalid runtime socket path';; esac
  [ -S "$path" ] && [ ! -L "$path" ] || fail 'socket marker does not identify a live socket'
  READ_SOCKET=$path
}
watch() {
  local sock1 sock2 n child=
  trap 'stop_child "$child"; exit 143' TERM INT
  read_socket
  sock1=$READ_SOCKET
  echo "[$PREFIX] SOCK1=$sock1"
  verify_client
  local args_full=("$CLIENT" --socket "$sock1" --sync-dir "$SYNC_DIR" --mode full --out "$OUT_DIR/${PREFIX}_wl_full.json")
  printf 'CLIENT_FULL_ARGV'; printf ' %q' "${args_full[@]}"; printf '\n'
  "${args_full[@]}" &
  child=$!
  wait "$child"
  child=
  verify_client
  printf 'CLIENT_FULL_EXIT=0 CLIENT_SHA256=%s\n' "$CLIENT_SHA256"
  shasum -a 256 "$OUT_DIR/${PREFIX}_wl_full.json"
  wait_marker "$SYNC_DIR/stopped_1" 120
  n=120
  while [ -e "$sock1" ] || [ -L "$sock1" ]; do
    [ "$n" -gt 0 ] || fail 'first session socket remained after Stop'
    n=$((n - 1)); sleep 0.25
  done
  echo "[$PREFIX] SOCK1_AFTER_STOP_EXISTS=NO"
  wait_marker "$SYNC_DIR/restarted" 120
  read_socket
  sock2=$READ_SOCKET
  [ "$sock1" != "$sock2" ] || fail 'restart reused first session socket'
  echo "[$PREFIX] SOCK2=$sock2 (distinct=YES)"
  verify_client
  local args_restart=("$CLIENT" --socket "$sock2" --sync-dir "$SYNC_DIR" --mode restart --out "$OUT_DIR/${PREFIX}_wl_restart.json")
  printf 'CLIENT_RESTART_ARGV'; printf ' %q' "${args_restart[@]}"; printf '\n'
  "${args_restart[@]}" &
  child=$!
  wait "$child"
  child=
  verify_client
  printf 'CLIENT_RESTART_EXIT=0 CLIENT_SHA256=%s\n' "$CLIENT_SHA256"
  shasum -a 256 "$OUT_DIR/${PREFIX}_wl_restart.json"
}
watch > "$OUT_DIR/client.log" 2>&1 &
WATCH_PID=$!

# Disable parallel test workers: one private handshake belongs to one test.
# XCTest runner reads these explicit environment variables, never /tmp defaults.
TEST_RUNNER_WWN_SHOT_PREFIX="$PREFIX" \
TEST_RUNNER_WWN_SHOT_DIR="$OUT_DIR" \
TEST_RUNNER_WWN_SYNC_DIR="$SYNC_DIR" \
xcodebuild test \
  -project "$PROJECT" \
  -scheme WawonaProductUITests \
  -destination "id=$UDID" \
  -parallel-testing-enabled NO \
  CODE_SIGNING_ALLOWED=YES \
  CODE_SIGN_IDENTITY="-" \
  -resultBundlePath "$OUT_DIR/${PREFIX}.xcresult" \
  > "$OUT_DIR/xcodebuild.log" 2>&1 &
TEST_PID=$!
# Bound the complete proof; retain raw logs and result bundle on every failure.
# The periodic supervisor exits immediately if either child fails.
for ((attempt=0; attempt<1200; attempt++)); do
  if [ -n "$WATCH_PID" ] && ! kill -0 "$WATCH_PID" 2>/dev/null; then
    if wait "$WATCH_PID"; then WATCH_PID=; else cat "$OUT_DIR/client.log" >&2; fail 'Wayland client/watcher failed'; fi
  fi
  if [ -n "$TEST_PID" ] && ! kill -0 "$TEST_PID" 2>/dev/null; then
    if wait "$TEST_PID"; then
      TEST_PID=
      # A successful process alone can mean no tests ran. Check before
      # waiting for a handshake that such a test will never produce.
      grep -E 'Test Case .*testHandshakeFullProductLifecycle.* passed' "$OUT_DIR/xcodebuild.log" >/dev/null || fail 'required XCTest did not pass'
      grep -F '** TEST SUCCEEDED **' "$OUT_DIR/xcodebuild.log" >/dev/null || fail 'missing successful XCTest summary'
    else
      cat "$OUT_DIR/xcodebuild.log" >&2
      fail 'xcodebuild test failed'
    fi
  fi
  if [ -z "$WATCH_PID" ] && [ -z "$TEST_PID" ]; then
    cat "$OUT_DIR/client.log"
    [ -s "$OUT_DIR/${PREFIX}_wl_full.json" ] && [ -s "$OUT_DIR/${PREFIX}_wl_restart.json" ] || fail 'missing client receipts'
    echo "[$PREFIX] RUN_COMPLETE"
    exit 0
  fi
  sleep 0.25
done
fail 'overall proof deadline exceeded'
