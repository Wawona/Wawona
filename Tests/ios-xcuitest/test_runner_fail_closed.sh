#!/usr/bin/env bash
# Tests runner orchestration only; mocked Xcode and client are not product proof.
set -euo pipefail
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd -P)
TMP=$(mktemp -d /tmp/wwn-runner-test.XXXXXXXX)
trap 'rm -rf "$TMP"' EXIT
mkdir -p "$TMP/bin" "$TMP/output" "$TMP/app" "$TMP/project"
# Real filesystem socket type without any actual simulator or Wayland compositor.
cat > "$TMP/socket.rs" <<'RS'
use std::{env, os::unix::net::UnixListener, path::Path, time::Duration};
fn main() {
    let p = env::args().nth(1).unwrap();
    let _sock = UnixListener::bind(&p).unwrap();
    while Path::new(&p).exists() { std::thread::sleep(Duration::from_millis(20)); }
}
RS
rustc "$TMP/socket.rs" -o "$TMP/bin/test-socket"
cat > "$TMP/bin/xcrun" <<'SH'
#!/usr/bin/env bash
set -euo pipefail
if [ "$2" = get_app_container ]; then printf '%s\n' "$MOCK_DATA"; fi
SH
cat > "$TMP/bin/xcodebuild" <<'SH'
#!/usr/bin/env bash
set -euo pipefail
s=$TEST_RUNNER_WWN_SYNC_DIR
m=$MOCK_DATA/tmp/wawona-active-socket.txt
if [ "$MOCK_MODE" = xcode-error ]; then exit 65; fi
if [ "$MOCK_MODE" = no-test ]; then echo '** TEST SUCCEEDED **'; exit 0; fi
p1=$MOCK_ROOT/one/wayland-0
p2=$MOCK_ROOT/two/wayland-0
mkdir "$MOCK_ROOT/one" "$MOCK_ROOT/two"
test-socket "$p1" &
a=$!; b=
trap 'rm -f "$p1" "$p2"; wait "$a" 2>/dev/null || :; if [ -n "$b" ]; then wait "$b" 2>/dev/null || :; fi' EXIT
while [ ! -S "$p1" ]; do sleep 0.02; done
printf '%s' "$p1" > "$m"
for ((n=0; n<100; n++)); do [ ! -f "$s/mock_full" ] || break; sleep 0.05; done
[ -f "$s/mock_full" ] || exit 2
: > "$s/stopped_1"
rm -f "$p1"
wait "$a"
if [ "$MOCK_MODE" = reused ]; then sleep 0.6; p2=$p1; fi
test-socket "$p2" &
b=$!
while [ ! -S "$p2" ]; do sleep 0.02; done
printf '%s' "$p2" > "$m"
: > "$s/restarted"
for ((n=0; n<100; n++)); do [ ! -f "$s/mock_restart" ] || break; sleep 0.05; done
[ -f "$s/mock_restart" ] || exit 2
if [ "$MOCK_MODE" != no-summary ]; then
  echo "Test Case '-[WawonaProductUITests testHandshakeFullProductLifecycle]' passed (1 seconds)."
  echo '** TEST SUCCEEDED **'
fi
SH
# Fake client deliberately returns explicit statuses to exercise runner plumbing.
cat > "$TMP/bin/mock-client" <<'SH'
#!/usr/bin/env bash
set -euo pipefail
while [ "$#" -gt 0 ]; do
 case "$1" in --mode) mode=$2;; --out) out=$2;; --sync-dir) sync=$2;; --socket) sock=$2;; *) exit 2;; esac
 shift 2
done
[ -S "$sock" ] || exit 3
if [ "$MOCK_MODE" = client-error ] && [ "$mode" = full ]; then exit 42; fi
if [ "$MOCK_MODE" = restart-error ] && [ "$mode" = restart ]; then exit 42; fi
printf '{"mock":true}\n' > "$out"
: > "$sync/mock_$mode"
SH
cat > "$TMP/bin/cargo" <<'SH'
#!/usr/bin/env bash
set -euo pipefail
if [ "$MOCK_MODE" = build-error ]; then exit 1; fi
[ "$1" = build ] || exit 2
mkdir -p "$CARGO_TARGET_DIR/debug"
ln -sf "$MOCK_ROOT/../bin/mock-client" "$CARGO_TARGET_DIR/debug/wwn-shm-handshake"
SH
chmod +x "$TMP/bin/cargo"
chmod +x "$TMP/bin/xcrun" "$TMP/bin/xcodebuild" "$TMP/bin/mock-client"
export PATH="$TMP/bin:$PATH"
run_case() {
  local name=$1 want=$2 rc
  export MOCK_MODE=$name MOCK_ROOT="$TMP/$name" MOCK_DATA="$TMP/$name/data" CARGO_TARGET_DIR="$TMP/$name/target"
  mkdir -p "$MOCK_DATA/tmp"
  if [ "$name" = stale ]; then : > "$MOCK_DATA/tmp/wawona-active-socket.txt"; fi
  # Reuse test substitutes only for control flow; no simulator commands execute.
  set +e
  "$ROOT/scripts/run_ios_xcuitest.sh" TEST-UDID "$name" "$TMP/app" "$TMP/project" "$TMP/output" > "$TMP/$name.log" 2>&1
  rc=$?
  set -e
  if [ "$want" = success ]; then
    [ "$rc" -eq 0 ] && grep -q RUN_COMPLETE "$TMP/$name.log" || { cat "$TMP/$name.log"; exit 1; }
  else
    [ "$rc" -ne 0 ] && ! grep -q RUN_COMPLETE "$TMP/$name.log" || { cat "$TMP/$name.log"; exit 1; }
    local reason
    case "$name" in
      stale) reason='pre-existing socket marker';;
      build-error) reason='Rust handshake client build failed';;
      xcode-error) reason='xcodebuild test failed';;
      no-test|no-summary) reason='required XCTest did not pass';;
      client-error|restart-error) reason='Wayland client/watcher failed';;
      reused) reason='restart reused first session socket';;
      *) exit 2;;
    esac
    grep -F "$reason" "$TMP/$name.log" >/dev/null || { cat "$TMP/$name.log"; exit 1; }
  fi
  echo "$name: PASS (rc=$rc)"
}
run_case stale failure
run_case build-error failure
run_case xcode-error failure
run_case no-test failure
run_case client-error failure
run_case restart-error failure
run_case reused failure
run_case no-summary failure
run_case success success
