#!/bin/sh
# Persistent rootless compositor session. `open` reparents the app so it
# survives the shell that started it. Does not install a launchd service.
set -eu
ROOT=$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)
APP=${WAWONA_APP:-$ROOT/.build/exact/macos/Wawona.app}
RT=${WAWONA_RUNTIME_DIR:-/tmp/wawona-graphical-$UID}
BIN="$APP/Contents/MacOS/Wawona"
LOG=${WAWONA_HOST_LOG:-/tmp/wawona-graphical-host.log}

case ${1:-start} in
start)
  test -x "$BIN"
  mkdir -m 700 -p "$RT"
  chmod 700 "$RT"
  rm -f "$RT/wayland-0" "$RT/wayland-0.lock"
  # The app reads --runtime-dir itself. open does not forward the environment.
  open -n "$APP" --args --compositor-host --present-trace --runtime-dir "$RT" || true
  # open does not attach stdout. Launch the binary under launchd's user
  # domain only when open cannot pass the runtime directory. The binary
  # applies --runtime-dir before binding the socket.
  if ! pgrep -f "$BIN --compositor-host" >/dev/null 2>&1; then
    echo "open did not start $BIN" >&2
    exit 1
  fi
  i=0
  while [ "$i" -lt 50 ]; do
    if [ -S "$RT/wayland-0" ]; then
      echo "runtime $RT"
      echo "socket $RT/wayland-0"
      pgrep -lf "$BIN --compositor-host" | head -1
      exit 0
    fi
    i=$((i + 1))
    sleep 0.1
  done
  echo "socket did not appear in $RT" >&2
  exit 1
  ;;
stop)
  pkill -f "$BIN --compositor-host" || true
  ;;
*)
  echo "usage: $0 start|stop" >&2
  exit 2
  ;;
esac
