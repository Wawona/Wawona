#!/usr/bin/env bash
# True native X11-hosted Weston session for each product width. No web or synthetic UI.
set -euo pipefail
profile=$1
display_num=$2
width=$3
height=$4
shell=$5
theme=${6:-Adwaita}
out="$GITHUB_WORKSPACE/evidence/$profile"
mkdir -p "$out"
export DISPLAY=":$display_num"
Xvfb "$DISPLAY" -screen 0 "${width}x${height}x24" -nolisten tcp -ac > "$out/xvfb.log" 2>&1 &
xvfb=$!
weston_pid=
app=
cleanup() {
  for pid in "$app" "$weston_pid" "$xvfb"; do
    test -z "$pid" || kill "$pid" 2>/dev/null || true
  done
}
trap cleanup EXIT
for i in $(seq 1 100); do xdpyinfo >/dev/null 2>&1 && break; kill -0 "$xvfb"; sleep .1; done
xdpyinfo >/dev/null
export XDG_RUNTIME_DIR="$RUNNER_TEMP/$profile-wayland"
mkdir -m 700 "$XDG_RUNTIME_DIR"
export WAYLAND_DISPLAY="$profile-wayland"
weston --backend=x11-backend.so --shell="$shell" --socket="$WAYLAND_DISPLAY" --width="$width" --height="$height" --idle-time=0 --no-config --use-pixman --log="$out/weston.log" &
weston_pid=$!
for i in $(seq 1 100); do test -S "$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY" && break; kill -0 "$weston_pid"; sleep .1; done
test -S "$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY"
export GDK_BACKEND=wayland GSK_RENDERER=cairo GTK_THEME="$theme" GTK_A11Y=atspi NO_AT_BRIDGE=0
native_rc=0
if test "$profile" = product-compact-540; then
  set +e
  (cd exact-candidate && RUSTUP_TOOLCHAIN=1.100.1 RUSTFLAGS='--cfg exact_native --cfg exact_scene_admission' cargo test --locked --offline -p exact-linux --features providers,script,wayland-desktop --lib seeded_toolbar_native_button_dispatches_its_exact_target -- --ignored --nocapture) 2>&1 | tee "$out/native-toolbar-gtk.txt"
  native_rc=$?
  set -e
fi
(cd "$(dirname "$WAWONA_NATIVE_APP")" && exec env -u LD_LIBRARY_PATH -u LD_PRELOAD -u LD_AUDIT "$WAWONA_NATIVE_APP") > "$out/launch.log" 2>&1 &
app=$!
sleep 5
kill -0 "$app"
xwininfo -root -tree > "$out/outer-native-window.txt"
import -window root "$out/product-first-frame.png"
outer=$(awk '/"Weston Compositor - screen[0-9]+"/ {print $1; exit}' "$out/outer-native-window.txt")
test -n "$outer"
# No EWMH window-name preflight: the actual observed XID is passed to the
# accessible harness; only its keyboard step needs to focus Weston.
printf '%s\n' "$outer" > "$out/outer-window-id.txt"
/usr/bin/python3 verification/linux-exact3/native-interaction.py "$out" "$profile" "$outer"
test "$native_rc" -eq 0
kill -0 "$app"
kill "$app"; wait "$app" || true
app=
