#!/usr/bin/env bash
# Source review only. Requires explicit approval and disposable hosted emulator.
set -euo pipefail
test "${CI:-}" = true
test "${GITHUB_ACTIONS:-}" = true
test "$(uname -m)" = x86_64
: "${EXACT_CHECKOUT:?}" "${ANDROID_HOME:?}" "${ANDROID_SERIAL:?}" "${RUNNER_TEMP:?}" "${PROOF_DIR:?}" "${KOTLIN_STDLIB_SHA256:?approved canonical stdlib digest required}" "${ADB_BIN:?pinned SDK adb}"
test -x "$ADB_BIN"
test "$(readlink -f "$ADB_BIN")" = "$(readlink -f "$ANDROID_HOME/platform-tools/adb")"
adb() { timeout 30 "$ADB_BIN" "$@"; }
[[ "$ANDROID_SERIAL" =~ ^emulator-[0-9]+$ ]]
root=$(cd "$EXACT_CHECKOUT" && pwd)
here=$(cd "$(dirname "$0")" && pwd)
test "$(git -C "$root" rev-parse HEAD)" = 145bc614308b52052315123310f08378d07f2267
test "$(git -C "$root" rev-parse HEAD^{tree})" = 5b9e8b89cf70109568d515eeb2ca177987db39e1
test -z "$(git -C "$root" status --porcelain)"
test "$(adb -s "$ANDROID_SERIAL" shell getprop ro.product.cpu.abi | tr -d '\r')" = x86_64
test "$(adb -s "$ANDROID_SERIAL" shell getprop ro.build.version.sdk | tr -d '\r')" = 36
test "$(adb -s "$ANDROID_SERIAL" shell getprop sys.boot_completed | tr -d '\r')" = 1
stage=$(mktemp -d "$RUNNER_TEMP/native-search.XXXXXX")
mkdir -p "$stage/java" "$stage/kt" "$stage/dex"
ln -s "$PROOF_DIR" "$stage/evidence"
trap 'status=$?; printf "build_and_test_exit=%s\n" "$status" > "$PROOF_DIR/build-exit.txt"' EXIT
sdk="$ANDROID_HOME/platforms/android-36/android.jar"
bt="$ANDROID_HOME/build-tools/36.0.0"
stdlib="${KOTLIN_STDLIB:?pin actual canonical Kotlin stdlib}"
test "$KOTLIN_STDLIB_SHA256" = bd8250210584cb659847dce9cda660f8e9906e5def7fbebcea93dc6dcb6a88a3
test -s "$sdk"; test -s "$stdlib"
{
  java -version; javac -version; kotlinc -version; timeout 15 "$ADB_BIN" version
  cat "$ANDROID_HOME/platforms/android-36/source.properties"
  unzip -p "$stdlib" META-INF/MANIFEST.MF | grep -Ei 'Implementation-Version|Kotlin-Version'
} > "$PROOF_DIR/toolchain.txt" 2>&1
grep -E '^javac 17\.0\.21\.1([[:space:]]|$)' "$PROOF_DIR/toolchain.txt"
grep -F 'kotlinc-jvm 2.4.21' "$PROOF_DIR/toolchain.txt"
printf '%s  %s\n' d9eb9da824d9e247a352f570f01e1169e725b2954bca9e283a71786c59b59f9a "$sdk" | sha256sum -c
printf '%s  %s\n' "$KOTLIN_STDLIB_SHA256" "$stdlib" | sha256sum -c
unzip -p "$stdlib" META-INF/MANIFEST.MF | tr -d '\r' | grep -Fx 'Implementation-Version: 2.4.21'

find "$root/android/shell/java" -name '*.java' -print0 | sort -z | xargs -0 timeout 120 javac --release 17 -cp "$sdk" -d "$stage/java"
# Same full Kotlin inventory as canonical JVM harness, no test-only Android stubs.
mapfile -d '' -t sources < <(find "$root/android/hybrid/app/src/main/java" -name '*.kt' ! -name '*Stub.kt' -print0 | sort -z)
timeout 360 kotlinc -jvm-target 17 -no-stdlib -no-reflect -cp "$sdk:$stage/java:$stdlib" "${sources[@]}" "$root/android/hybrid/app/src/main/java/exact/android/ExactProtocolStub.kt" "$root/modules/packages/clipboard/android/ClipboardText.kt" "$here/NativeSearchFixture.kt" -d "$stage/kt"
jar cf "$stage/host.jar" -C "$stage/java" . -C "$stage/kt" .
timeout 120 "$bt/d8" --min-api 29 --lib "$sdk" --output "$stage/dex" "$stage/host.jar" "$stdlib"
"$bt/aapt2" compile --dir "$here/res" -o "$stage/resources.zip"
"$bt/aapt2" link -I "$sdk" --manifest "$here/AndroidManifest.xml" -o "$stage/unsigned.apk" "$stage/resources.zip"
(cd "$stage/dex" && zip -q "$stage/unsigned.apk" classes*.dex)
"$bt/zipalign" -f 4 "$stage/unsigned.apk" "$stage/aligned.apk"
# Ephemeral fixture key only, not Wawona or production signing.
keytool -genkeypair -keystore "$stage/test.keystore" -storepass fixture-only -keypass fixture-only -alias fixture -dname CN=NativeSearchFixture -keyalg RSA -keysize 2048 -validity 2
"$bt/apksigner" sign --ks "$stage/test.keystore" --ks-pass pass:fixture-only --key-pass pass:fixture-only --out "$stage/fixture.apk" "$stage/aligned.apk"
"$bt/apksigner" verify --verbose --print-certs "$stage/fixture.apk" > "$stage/evidence/signer.txt"
! unzip -l "$stage/fixture.apk" | grep -E 'lib/.*\.so$'
sha256sum "$stage/fixture.apk" "$sdk" "$stdlib" "$here/NativeSearchFixture.kt" "$here/AndroidManifest.xml" > "$stage/evidence/inputs.sha256"
adb -s "$ANDROID_SERIAL" install "$stage/fixture.apk"
adb -s "$ANDROID_SERIAL" shell getprop ro.build.fingerprint > "$stage/evidence/device.txt"
adb -s "$ANDROID_SERIAL" shell wm size >> "$stage/evidence/device.txt"
adb -s "$ANDROID_SERIAL" shell wm density >> "$stage/evidence/device.txt"
adb -s "$ANDROID_SERIAL" shell ime enable org.exact.native.search.fixture/exact.android.NativeSearchFixtureIme
adb -s "$ANDROID_SERIAL" shell ime set org.exact.native.search.fixture/exact.android.NativeSearchFixtureIme
test "$(adb -s "$ANDROID_SERIAL" shell settings get secure default_input_method | tr -d '\r')" = org.exact.native.search.fixture/exact.android.NativeSearchFixtureIme
adb -s "$ANDROID_SERIAL" shell settings put secure show_ime_with_hard_keyboard 1
test "$(adb -s "$ANDROID_SERIAL" shell settings get secure show_ime_with_hard_keyboard | tr -d '\r')" = 1
failed=0
for theme in light dark; do
  dir="$stage/evidence/$theme"; mkdir -p "$dir"
  phase=pass
  fail() { if test "$phase" = pass; then phase="$1"; fi; }
  if ! adb -s "$ANDROID_SERIAL" shell cmd uimode night "$(test "$theme" = dark && echo yes || echo no)" ||
     ! adb -s "$ANDROID_SERIAL" shell am force-stop org.exact.native.search.fixture ||
     ! adb -s "$ANDROID_SERIAL" shell run-as org.exact.native.search.fixture rm -rf files; then
    printf 'setup-failed\n' > "$PROOF_DIR/$theme.verdict"; printf 'setup=false\n' > "$dir/gates.txt"; failed=1; continue
  fi
  set +e
  timeout 240 "$ADB_BIN" -s "$ANDROID_SERIAL" shell am instrument -w -r -e theme "$theme" org.exact.native.search.fixture/exact.android.NativeSearchFixtureInstrumentation | tee "$dir/instrumentation.log"
  codes=("${PIPESTATUS[@]}")
  set -e
  {
    printf 'setup=true\ninstrumentation_exit=%s\ntee_exit=%s\n' "${codes[0]}" "${codes[1]}"
    if test "${codes[0]}" != 0 || test "${codes[1]}" != 0 ||
       ! grep -F 'INSTRUMENTATION_CODE: -1' "$dir/instrumentation.log" ||
       ! grep -F 'Native adapter fixture passed; no JNI or product proof' "$dir/instrumentation.log"; then printf 'instrumentation=false\n'; fail instrumentation-failed; else printf 'instrumentation=true\n'; fi
    if ! adb -s "$ANDROID_SERIAL" exec-out run-as org.exact.native.search.fixture tar -cf - files > "$dir/native-files.tar"; then printf 'archive=false\n'; fail archive-failed; else printf 'archive=true\n'; fi
    if ! timeout 30 tar -tf "$dir/native-files.tar" > "$dir/tar-inventory.txt"; then printf 'tar_valid=false\n'; fail archive-invalid; else printf 'tar_valid=true\n'; fi
    if ! adb -s "$ANDROID_SERIAL" logcat -d -t 250 > "$dir/logcat.txt"; then printf 'logcat=false\n'; fail log-failed; else printf 'logcat=true\n'; fi
    for file in matched-stock-exact-populated.png matched-stock-exact-final.png installed-ime-composing.png populated.xml geometry.txt; do
      if ! grep -Fx "files/$file" "$dir/tar-inventory.txt"; then printf 'artifact_%s=false\n' "$file"; fail missing-artifact; else printf 'artifact_%s=true\n' "$file"; fi
    done
  } > "$dir/gates.txt" 2>&1
  printf '%s\n' "$phase" > "$PROOF_DIR/$theme.verdict"
  if test "$phase" != pass; then failed=1; fi
done
test "$failed" = 0
printf 'Proof directory: %s\n' "$stage/evidence"
