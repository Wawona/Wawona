#!/usr/bin/env bash
# Source review only. Dedicated x86_64 free hosted runner.
set -euo pipefail
test "${CI:-}" = true; test "${GITHUB_ACTIONS:-}" = true; test "$(uname -m)" = x86_64
: "${ANDROID_HOME:?}" "${RUNNER_TEMP:?}" "${EXACT_CHECKOUT:?}"
here=$(cd "$(dirname "$0")" && pwd)
export PROOF_DIR="$RUNNER_TEMP/native-search-proof-r5"
mkdir "$PROOF_DIR"
printf 'Proof directory: %s (upload on always)\n' "$PROOF_DIR"
printf 'not-run\n' > "$PROOF_DIR/light.verdict"
printf 'not-run\n' > "$PROOF_DIR/dark.verdict"
export ANDROID_AVD_HOME=""
export ANDROID_SERIAL=emulator-5580
export ADB_BIN="$ANDROID_HOME/platform-tools/adb"
pid=
cleanup() {
  local status=$? cleanup_failed=0
  trap - EXIT
  if test -n "$pid"; then
    timeout 15 "$ADB_BIN" -s "$ANDROID_SERIAL" emu kill > "$PROOF_DIR/cleanup.log" 2>&1 || cleanup_failed=1
    for i in $(seq 1 10); do if ! kill -0 "$pid" 2>/dev/null; then break; fi; sleep 1; done
    if kill -0 "$pid" 2>/dev/null; then kill "$pid" 2>/dev/null || cleanup_failed=1; fi
    for i in $(seq 1 10); do if ! kill -0 "$pid" 2>/dev/null; then break; fi; sleep 1; done
    if kill -0 "$pid" 2>/dev/null; then kill -KILL "$pid" || cleanup_failed=1; fi
    wait "$pid" 2>/dev/null || true
    if ! timeout 15 "$ADB_BIN" devices > "$PROOF_DIR/cleanup-device-list.txt" 2> "$PROOF_DIR/cleanup-device-list-error.txt"; then
      cleanup_failed=1
      printf 'cleanup device list unavailable\n' >> "$PROOF_DIR/cleanup.log"
    elif grep -q "^$ANDROID_SERIAL[[:space:]]" "$PROOF_DIR/cleanup-device-list.txt"; then
      cleanup_failed=1
      printf 'owned emulator still listed\n' >> "$PROOF_DIR/cleanup.log"
    fi
  fi
  if test -n "$ANDROID_AVD_HOME"; then
    case "$ANDROID_AVD_HOME" in "$RUNNER_TEMP"/native-search-avd.*) rm -rf -- "$ANDROID_AVD_HOME" || cleanup_failed=1;; *) cleanup_failed=1;; esac
  fi
  { printf 'light='; cat "$PROOF_DIR/light.verdict"; printf 'dark='; cat "$PROOF_DIR/dark.verdict"; } > "$PROOF_DIR/theme-verdicts.txt"
  printf 'runner_exit=%s\ncleanup_failed=%s\n' "$status" "$cleanup_failed" > "$PROOF_DIR/runner-exit.txt"
  (cd "$PROOF_DIR" && find . -type f ! -name SHA256SUMS -print0 | sort -z | xargs -0 sha256sum > SHA256SUMS)
  if test "$cleanup_failed" != 0; then exit 1; fi
  exit "$status"
}
trap cleanup EXIT
# Official JetBrains exact compiler distribution independently hash-verified by reviewer.
kotstage=$(mktemp -d "$RUNNER_TEMP/native-search-kotlin.XXXXXX")
curl --fail --location --max-time 180 --output "$kotstage/compiler.zip" https://github.com/JetBrains/kotlin/releases/download/v2.4.21/kotlin-compiler-2.4.21.zip
test "$(stat -c %s "$kotstage/compiler.zip")" = 89733618
printf '%s  %s\n' 7cc140e76daf416a0424a5557f99afd7ca89ebd463ea1101261e3e01c33e75cd "$kotstage/compiler.zip" | sha256sum -c
timeout 60 unzip -q "$kotstage/compiler.zip" -d "$kotstage"
export KOTLIN_STDLIB="$kotstage/kotlinc/lib/kotlin-stdlib.jar"
export KOTLIN_STDLIB_SHA256=bd8250210584cb659847dce9cda660f8e9906e5def7fbebcea93dc6dcb6a88a3
test "$(stat -c %s "$KOTLIN_STDLIB")" = 1853315
printf '%s  %s\n' "$KOTLIN_STDLIB_SHA256" "$KOTLIN_STDLIB" | sha256sum -c
export PATH="$kotstage/kotlinc/bin:$PATH"
{ sha256sum "$kotstage/compiler.zip" "$KOTLIN_STDLIB"; timeout 15 kotlinc -version; } > "$PROOF_DIR/kotlin-distribution.txt" 2>&1
test -r /dev/kvm && test -w /dev/kvm
ANDROID_AVD_HOME=$(mktemp -d "$RUNNER_TEMP/native-search-avd.XXXXXX")
# Official Android Developers published Linux cmdline tools archive SHA256.
cmdstage=$(mktemp -d "$RUNNER_TEMP/native-search-cmdline.XXXXXX")
curl --fail --location --max-time 180 --output "$cmdstage/tools.zip" https://dl.google.com/android/repository/commandlinetools-linux-15859902_latest.zip
printf '%s  %s\n' 4e4c464f145a7512b57d088ac6c278c03c9eea610886b35a5e0804e74eedf583 "$cmdstage/tools.zip" | sha256sum -c
timeout 60 unzip -q "$cmdstage/tools.zip" -d "$cmdstage"
sdkmanager="$cmdstage/cmdline-tools/bin/sdkmanager"
avdmanager="$cmdstage/cmdline-tools/bin/avdmanager"
timeout 30 "$sdkmanager" --sdk_root="$ANDROID_HOME" --version > "$PROOF_DIR/cmdline-version.txt"
cat "$cmdstage/cmdline-tools/source.properties" >> "$PROOF_DIR/cmdline-version.txt"
timeout 600 "$sdkmanager" --sdk_root="$ANDROID_HOME" "system-images;android-36;google_apis;x86_64" "build-tools;36.0.0" "platforms;android-36" "emulator" "platform-tools" > "$PROOF_DIR/sdk-install.log" 2>&1
grep -Eq '^Pkg.Revision *= *7$' "$ANDROID_HOME/system-images/android-36/google_apis/x86_64/source.properties"
grep -Eq '^Pkg.Revision *= *36\.0\.0$' "$ANDROID_HOME/build-tools/36.0.0/source.properties"
grep -Eq '^Pkg.Revision *= *37\.3\.10$' "$ANDROID_HOME/emulator/source.properties"
# Platform Tools is a separate SDK package. Provision and pin before the
# first ADB call; never depend on runner PATH or an unverified ADB binary.
grep -Eq '^Pkg.Revision *= *37\.0\.3$' "$ANDROID_HOME/platform-tools/source.properties"
test -x "$ADB_BIN"
export PATH="$ANDROID_HOME/platform-tools:$ANDROID_HOME/emulator:$PATH"
test "$(readlink -f "$(command -v adb)")" = "$(readlink -f "$ADB_BIN")"
{
  printf 'sdk-root=%s\nadb-path=%s\n' "$ANDROID_HOME" "$(readlink -f "$ADB_BIN")"
  cat "$ANDROID_HOME/platform-tools/source.properties"
  timeout 15 "$ADB_BIN" version
  sha256sum "$ADB_BIN"
} > "$PROOF_DIR/adb-preflight.txt" 2>&1
grep -E '^Version 37\.0\.3([ -]|$)' "$PROOF_DIR/adb-preflight.txt"
timeout 15 "$ADB_BIN" start-server
timeout 15 "$ADB_BIN" devices > "$PROOF_DIR/pre-existing-devices.txt"
grep -Fx 'List of devices attached' "$PROOF_DIR/pre-existing-devices.txt"
test "$(sed '1d' "$PROOF_DIR/pre-existing-devices.txt" | awk 'NF {print $1}')" = ""
printf '%s  %s\n' d9eb9da824d9e247a352f570f01e1169e725b2954bca9e283a71786c59b59f9a "$ANDROID_HOME/platforms/android-36/android.jar" | sha256sum -c
timeout 15 "$ANDROID_HOME/emulator/emulator" -accel-check > "$PROOF_DIR/kvm.txt"
printf 'no\n' | timeout 60 "$avdmanager" create avd --name exact_search_fixture --package "system-images;android-36;google_apis;x86_64"
"$ANDROID_HOME/emulator/emulator" -avd exact_search_fixture -port 5580 -no-window -no-audio -no-snapshot -wipe-data -gpu swiftshader -accel on > "$PROOF_DIR/emulator.log" 2>&1 &
pid=$!
timeout 180 "$ADB_BIN" -s "$ANDROID_SERIAL" wait-for-device
for i in $(seq 1 90); do
  if test "$(timeout 10 "$ADB_BIN" -s "$ANDROID_SERIAL" shell getprop sys.boot_completed | tr -d '\r')" = 1; then break; fi
  sleep 2
done
test "$(timeout 10 "$ADB_BIN" -s "$ANDROID_SERIAL" shell getprop sys.boot_completed | tr -d '\r')" = 1
timeout 15 "$ADB_BIN" -s "$ANDROID_SERIAL" shell input keyevent KEYCODE_WAKEUP
timeout 15 "$ADB_BIN" -s "$ANDROID_SERIAL" shell wm dismiss-keyguard
timeout --kill-after=15 1200 bash "$here/build-and-test.sh"
