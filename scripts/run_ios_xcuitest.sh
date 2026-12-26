#!/usr/bin/env bash
set -euo pipefail

UDID="${1:?usage: run_ios_xcuitest.sh <SIMULATOR_UDID> <PREFIX>}"
PREFIX="${2:?usage: run_ios_xcuitest.sh <SIMULATOR_UDID> <PREFIX>}"
OUT_DIR="/tmp/wawona-exact3-037"
SYNC_DIR="$OUT_DIR/sync"
APP="/Users/8amps/Wawona/exact3-port/target/skelios/simulator-wawona-core-release/Wawona.app"

rm -rf "$SYNC_DIR"
mkdir -p "$OUT_DIR" "$SYNC_DIR"

xcrun simctl ui "$UDID" appearance dark
xcrun simctl install "$UDID" "$APP"
xcrun simctl terminate "$UDID" com.aspauldingcode.wawona.exact 2>/dev/null || true
DATA=$(xcrun simctl get_app_container "$UDID" com.aspauldingcode.wawona.exact data)
rm -f "$DATA/tmp/wawona-active-socket.txt" "$OUT_DIR/${PREFIX}_wl_full.json" "$OUT_DIR/${PREFIX}_wl_restart.json"

# Host watcher drives Cycle 1 (RED -> touch -> GREEN -> rotate -> BLUE) and Cycle 2 (PURPLE restart)
(
  SOCK1=""
  for i in $(seq 1 120); do
    if [ -s "$DATA/tmp/wawona-active-socket.txt" ]; then
      SOCK1=$(cat "$DATA/tmp/wawona-active-socket.txt")
      echo "[$PREFIX] SOCK1=$SOCK1"
      python3 /tmp/wwn_ios_wl_client_037.py --socket "$SOCK1" --sync-dir "$SYNC_DIR" --mode full --out "$OUT_DIR/${PREFIX}_wl_full.json" || true
      break
    fi
    sleep 0.25
  done

  # Wait for Cycle 1 Stop and verify SOCK1 unlinked
  for i in $(seq 1 120); do
    if [ -f "$SYNC_DIR/stopped_1" ]; then break; fi
    sleep 0.2
  done
  sleep 0.6
  echo "[$PREFIX] SOCK1_AFTER_STOP_EXISTS=$(test -n "$SOCK1" && test -e "$SOCK1" && echo YES || echo NO)"

  # Wait for Cycle 2 Restart and connect a brand-new client -> PURPLE
  for i in $(seq 1 120); do
    if [ -f "$SYNC_DIR/restarted" ] && [ -s "$DATA/tmp/wawona-active-socket.txt" ]; then
      SOCK2=$(cat "$DATA/tmp/wawona-active-socket.txt")
      echo "[$PREFIX] SOCK2=$SOCK2 (distinct=$(test "$SOCK1" != "$SOCK2" && echo YES || echo NO))"
      python3 /tmp/wwn_ios_wl_client_037.py --socket "$SOCK2" --sync-dir "$SYNC_DIR" --mode restart --out "$OUT_DIR/${PREFIX}_wl_restart.json" || true
      break
    fi
    sleep 0.2
  done
) &
WATCH_PID=$!

TEST_RUNNER_WWN_SHOT_PREFIX="$PREFIX" xcodebuild test \
  -project /tmp/wwn_xcuitest/WawonaXCUITest.xcodeproj \
  -scheme WawonaProductUITests \
  -destination "id=$UDID" \
  CODE_SIGNING_ALLOWED=YES \
  CODE_SIGN_IDENTITY="-" \
  -resultBundlePath "$OUT_DIR/${PREFIX}.xcresult" \
  2>&1 | grep -E "WWN_PIXEL|Test Case|TEST SUCCEEDED|TEST FAILED|error:|XCTAssert" || true

wait $WATCH_PID || true
echo "[$PREFIX] RUN_COMPLETE"
