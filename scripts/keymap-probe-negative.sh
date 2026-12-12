#!/bin/sh
# Negative controls for AA.04b.1a (isolated RT, not PID 29371).
set -eu
ROOT=$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)
HOST_BIN="$ROOT/target/debug/wawona-macos-compositor-host"
RT="/tmp/wawona-keymap-negative-$UID"
GOOD="$ROOT/.deps/macosx-candidate-xkb/share/X11/xkb"

test -x "$HOST_BIN" || {
	echo "keymap-probe-negative: build compositor-host first" >&2
	exit 2
}

mkdir -m 700 -p "$RT"
rm -f "$RT/wayland-0"

fail_start() {
	desc="$1"
	if XDG_RUNTIME_DIR="$RT" "$HOST_BIN" >/tmp/wawona-keymap-neg.out 2>&1; then
		echo "keymap-probe-negative: expected start failure ($desc)" >&2
		cat /tmp/wawona-keymap-neg.out >&2
		exit 1
	fi
	ok "refused $desc"
}

ok() { echo "ok $1"; }

# Missing database.
export WAWONA_XKB_DATAROOT="/tmp/wawona-xkb-missing-$UID"
fail_start "missing_database"

# Malformed database (rules file present but empty).
BAD="/tmp/wawona-xkb-bad-$UID/share/X11/xkb"
mkdir -p "$BAD/rules"
touch "$BAD/rules/evdev"
export WAWONA_XKB_DATAROOT="$BAD"
fail_start "malformed_database"

# Valid lab root should start (quick smoke).
export WAWONA_XKB_DATAROOT="$GOOD"
test -f "$GOOD/rules/evdev" || {
	echo "keymap-probe-negative: run cargo xtask deps candidate-xkb" >&2
	exit 2
}
STAGING="${PORTS_STAGING:-$ROOT/../Ports/staging}"
export DYLD_LIBRARY_PATH="${STAGING}/lib"
"$HOST_BIN" >/tmp/wawona-keymap-neg-ok.out 2>&1 &
HPID=$!
sleep 0.5
kill "$HPID" 2>/dev/null || true
wait "$HPID" 2>/dev/null || true
grep -q 'Compositor started successfully' /tmp/wawona-keymap-neg-ok.out || {
	echo "keymap-probe-negative: good dataroot failed to start" >&2
	cat /tmp/wawona-keymap-neg-ok.out >&2
	exit 1
}
ok "valid_dataroot_starts"

echo "keymap-probe-negative: pass"