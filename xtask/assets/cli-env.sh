#!/bin/sh
# Sourced by Wawona CLI wrappers. Rewritten by cargo xtask install.
APP="${WAWONA_CLI_APP:-@APP@}"
NAME="${WAWONA_CLI_NAME:-}"

WAWONA_CLI_BIN=""
for cand in \
  "$APP/Contents/Resources/bin/$NAME" \
  "$APP/Contents/MacOS/$NAME"
do
  if [ -f "$cand" ] && [ -x "$cand" ]; then
    WAWONA_CLI_BIN="$cand"
    break
  fi
done
if [ -z "$WAWONA_CLI_BIN" ]; then
  echo "wawona: bundled '$NAME' missing in $APP" >&2
  echo "Hint: cargo xtask install" >&2
  exit 127
fi

MODEB=0
# Classic Take Over: Apple WindowServer is gone. The session compositor
# uses iland DRM/KMS/GBM. Do not trust leaked WWN_MODEB_TTY while Aqua is up.
if ! /usr/bin/pgrep -x WindowServer >/dev/null 2>&1; then
  MODEB=1
fi

uid="$(id -u)"
runtime_dir_default="/tmp/wawona-$uid"
runtime_env_file="$runtime_dir_default/wawona-env.sh"
# A caller inside a nested compositor already has a live WAYLAND_DISPLAY.
# Sourcing wawona-env.sh would steal the client onto the host socket.
# Keep a live caller socket.# macOS Terminal.app has none, so it still attaches to Wawona.
_wawona_saved_display="${WAYLAND_DISPLAY:-}"
_wawona_saved_socket="${WAYLAND_SOCKET:-}"
_wawona_saved_runtime="${XDG_RUNTIME_DIR:-}"
_wawona_keep_caller=0
if [ -n "$_wawona_saved_socket" ]; then
  _wawona_keep_caller=1
elif [ -n "$_wawona_saved_display" ]; then
  _rt="${_wawona_saved_runtime:-$runtime_dir_default}"
  case "$_wawona_saved_display" in
    /*) _sock="$_wawona_saved_display" ;;
    *) _sock="$_rt/$_wawona_saved_display" ;;
  esac
  if [ -S "$_sock" ]; then
    _wawona_keep_caller=1
  fi
  unset _rt _sock
fi
if [ "$_wawona_keep_caller" -eq 1 ]; then
  # Already a client of a compositor. Stay on it.
  export WAWONA_CLI_NESTED_PARENT=1
  unset WWN_MODEB_TTY WWN_MODEB_INSERT
elif [ "$MODEB" -eq 1 ]; then
  unset WAWONA_CLI_NESTED_PARENT
  unset WAYLAND_DISPLAY WAYLAND_SOCKET DISPLAY
  export WWN_MODEB_TTY=1
else
  unset WAWONA_CLI_NESTED_PARENT
  unset WWN_MODEB_TTY WWN_MODEB_INSERT
fi
if [ "$MODEB" -eq 0 ] && [ "$_wawona_keep_caller" -eq 0 ] && [ -f "$runtime_env_file" ]; then
  # shellcheck source=/dev/null
  . "$runtime_env_file" || true
fi
export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-$runtime_dir_default}"
if [ "$MODEB" -eq 0 ]; then
  export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
fi
if [ ! -d "$XDG_RUNTIME_DIR" ]; then
  mkdir -p "$XDG_RUNTIME_DIR"
  chmod 700 "$XDG_RUNTIME_DIR"
fi
if [ "$MODEB" -eq 0 ] && [ "$_wawona_keep_caller" -eq 0 ]; then
SOCKET_PATH="$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY"
if [ ! -S "$SOCKET_PATH" ] && command -v launchctl >/dev/null 2>&1; then
  launchctl kickstart -k "gui/$uid/com.aspauldingcode.wawona.compositorhost" >/dev/null 2>&1 || true
  if [ -f "$runtime_env_file" ]; then
    # shellcheck source=/dev/null
    . "$runtime_env_file" || true
    export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-$runtime_dir_default}"
    export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
    SOCKET_PATH="$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY"
  fi
  i=0
  while [ ! -S "$SOCKET_PATH" ] && [ "$i" -lt 50 ]; do
    sleep 0.1
    i=$((i + 1))
  done
fi
fi
if [ "$_wawona_keep_caller" -eq 1 ]; then
  if [ -n "$_wawona_saved_runtime" ]; then
    export XDG_RUNTIME_DIR="$_wawona_saved_runtime"
  fi
  if [ -n "$_wawona_saved_display" ]; then
    export WAYLAND_DISPLAY="$_wawona_saved_display"
  fi
  if [ -n "$_wawona_saved_socket" ]; then
    export WAYLAND_SOCKET="$_wawona_saved_socket"
  fi
fi
unset _wawona_saved_display _wawona_saved_socket _wawona_saved_runtime _wawona_keep_caller

export WAWONA_APP_BUNDLE_ROOT="$APP"
export WAWONA_APP_BIN="$APP/Contents/MacOS/Wawona"

share=""
for d in "$APP/Contents/Resources/share" "$APP/share"; do
  if [ -d "$d" ]; then
    share="$d"
    break
  fi
done
if [ -n "$share" ]; then
  export WAWONA_SHARE_ROOT="$share"
  export XDG_DATA_DIRS="$share${XDG_DATA_DIRS:+:$XDG_DATA_DIRS}"
fi

lib=""
for d in "$APP/Contents/Resources/lib" "$APP/lib"; do
  if [ -d "$d" ]; then
    lib="$d"
    break
  fi
done
if [ -n "$lib" ]; then
  export WAWONA_LIB_ROOT="$lib"
fi

icons=""
for d in "$APP/Contents/Resources/share/icons" "$APP/share/icons"; do
  if [ -d "$d" ]; then
    icons="$d"
    break
  fi
done
if [ -n "$icons" ]; then
  export XCURSOR_PATH="$icons"
  export XCURSOR_THEME="Adwaita"
  export XCURSOR_SIZE="${XCURSOR_SIZE:-24}"
fi

fonts=""
for d in "$APP/share/fonts" "$APP/Contents/Resources/share/fonts"; do
  if [ -d "$d" ]; then
    fonts="$d"
    break
  fi
done
if [ -n "$fonts" ]; then
  fc_dir="${HOME}/Library/Caches/Wawona"
  mkdir -p "$fc_dir/cache"
  fc_file="$fc_dir/cli-fonts.conf"
  cat > "$fc_file" <<FC
<?xml version="1.0"?>
<!DOCTYPE fontconfig SYSTEM "urn:fontconfig:fonts.dtd">
<fontconfig>
  <dir>$fonts</dir>
  <cachedir>$fc_dir/cache</cachedir>
  <alias>
    <family>monospace</family>
    <prefer><family>DejaVuSansM Nerd Font Mono</family></prefer>
    <prefer><family>DejaVu Sans Mono</family></prefer>
  </alias>
  <alias>
    <family>sans-serif</family>
    <prefer><family>DejaVu Sans</family></prefer>
  </alias>
  <config></config>
</fontconfig>
FC
  export FONTCONFIG_FILE="$fc_file"
  export FONTCONFIG_PATH="$fc_dir"
fi

if [ -d "$APP/Contents/Frameworks" ]; then
  export DYLD_LIBRARY_PATH="$APP/Contents/Frameworks${DYLD_LIBRARY_PATH:+:$DYLD_LIBRARY_PATH}"
fi
# Never export DYLD_INSERT_LIBRARIES here. Apple /bin/* is arm64e.

bin_dir="$APP/Contents/Resources/bin"
if [ -d "$bin_dir" ]; then
  export PATH="$bin_dir:$PATH"
fi
