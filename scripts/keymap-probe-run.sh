#!/bin/sh
# Isolated compositor + Tests/keymap-probe (does not use graphical session PID 29371).
set -eu
ROOT=$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)
PORTS=$(CDPATH= cd -- "$ROOT/../Ports" && pwd)
RT="${WAWONA_KEYMAP_PROBE_RT:-/tmp/wawona-keymap-probe-$UID}"
BUILD="$ROOT/.build/keymap-probe"
HOST_BIN="$ROOT/target/debug/wawona-macos-compositor-host"
CLIENT_SRC="$ROOT/Tests/keymap-probe/keymap-client.c"
STAGING="${PORTS_STAGING:-$PORTS/staging}"
export WAWONA_XKB_DATAROOT="${WAWONA_XKB_DATAROOT:-/tmp/ports-xkb-1.13.2/share/X11/xkb}"

test -f "$WAWONA_XKB_DATAROOT/rules/evdev" || {
	echo "keymap-probe: missing XKB database at $WAWONA_XKB_DATAROOT (Ports xkeyboard-config prefix)" >&2
	exit 2
}

test -x "$STAGING/lib/libwayland-client.0.dylib" || {
	echo "keymap-probe: build Ports wayland first" >&2
	exit 2
}

mkdir -m 700 -p "$RT"
rm -f "$RT/wayland-0" "$RT/wayland-0.lock"

if [ ! -x "$HOST_BIN" ]; then
	(cd "$ROOT" && CARGO_BUILD_JOBS=2 cargo build --bin wawona-macos-compositor-host)
fi

SDK=$(xcrun --sdk macosx --show-sdk-path)
CC=$(xcrun --sdk macosx --find clang)
export PKG_CONFIG_LIBDIR="$STAGING/lib/pkgconfig"
CFLAGS=$(PKG_CONFIG_LIBDIR="$STAGING/lib/pkgconfig" pkg-config --cflags wayland-client)
mkdir -p "$BUILD"
"$CC" -isysroot "$SDK" -O2 $CFLAGS -o "$BUILD/keymap-client" "$CLIENT_SRC" \
  $(pkg-config --libs wayland-client) -Wl,-rpath,"$STAGING/lib"

XKB_LIB="/tmp/ports-xkb-1.13.2/lib"
if [ -f "$ROOT/.deps/macosx/store/0xvphnd6gyd3w9w0drd61gljm6camqv0-libxkbcommon-1.13.2/lib/libxkbcommon.0.dylib" ]; then
	XKB_LIB="$ROOT/.deps/macosx/store/0xvphnd6gyd3w9w0drd61gljm6camqv0-libxkbcommon-1.13.2/lib"
fi
export DYLD_LIBRARY_PATH="$XKB_LIB:${STAGING}/lib${DYLD_LIBRARY_PATH:+:$DYLD_LIBRARY_PATH}"

XDG_RUNTIME_DIR="$RT" "$HOST_BIN" &
HPID=$!
cleanup() { kill "$HPID" 2>/dev/null || true; wait "$HPID" 2>/dev/null || true; }
trap cleanup EXIT

i=0
while [ "$i" -lt 100 ]; do
	[ -S "$RT/wayland-0" ] && break
	i=$((i + 1))
	sleep 0.05
done
[ -S "$RT/wayland-0" ] || { echo "keymap-probe: socket missing in $RT" >&2; exit 1; }

rm -f /tmp/wawona-aa04b-keymap.txt
DYLD_LIBRARY_PATH="$STAGING/lib" "$BUILD/keymap-client" "$RT" wayland-0
test -s /tmp/wawona-aa04b-keymap.txt || { echo "keymap-probe: empty keymap file" >&2; exit 1; }
grep -q xkb_keycodes /tmp/wawona-aa04b-keymap.txt || { echo "keymap-probe: not xkb v1 text" >&2; exit 1; }
grep -q minimal /tmp/wawona-aa04b-keymap.txt && {
	echo "keymap-probe: MINIMAL_KEYMAP detected (fail)" >&2
	exit 1
}
echo "keymap-probe: PASS lines=$(wc -l < /tmp/wawona-aa04b-keymap.txt)"