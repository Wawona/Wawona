#!/bin/sh
# Windows GTK 4.24.2 Wayland client. Does not replace recipes/build/gtk.sh.
set -eu
ROOT=$(CDPATH= cd -- "$(dirname "$0")/../.." && pwd)
PREFIX=${PORTS_PREFIX:?set PORTS_PREFIX to the Windows Wayland prefix}
BUILD=${PORTS_BUILD:-$ROOT/build/gtk-windows-4.24.2}
SRC=${PORTS_SRC_WORK:-$ROOT/cache/work/gtk-windows-4.24.2}
TARBALL="$ROOT/cache/gtk-4.24.2.tar.xz"
URL="https://download.gnome.org/sources/gtk/4.24/gtk-4.24.2.tar.xz"
SHA=05561abc25d1b1400136bf79ab68830cb4b053d1922ae97e551b3f19755bf3cb
PATCH="$ROOT/patches/gtk-windows/gtk-4.24.2-windows-wayland.patch"

pkg-config --exists wayland-client || { echo "ports: wayland-client missing" >&2; exit 2; }
test "$(pkg-config --modversion wayland-client)" = "1.24.0" || { echo "ports: Windows GTK needs wayland-client 1.24.0" >&2; exit 2; }

if [ ! -f "$TARBALL" ]; then
	mkdir -p "$ROOT/cache"
	curl -fsSL -o "$TARBALL" "$URL"
fi
echo "$SHA  $TARBALL" | sha256sum -c -
rm -rf "$SRC"
mkdir -p "$SRC"
tar -xf "$TARBALL" -C "$SRC" --strip-components=1
patch -d "$SRC" -p1 < "$PATCH"
meson setup "$BUILD" "$SRC" --prefix="$PREFIX" \
	-Dwayland-backend=true \
	-Dwin32-backend=true \
	-Dx11-backend=false \
	-Dintrospection=disabled \
	-Dvulkan=disabled \
	-Dbuild-tests=false \
	-Dbuild-demos=true \
	-Dbuild-examples=true
ninja -C "$BUILD"
ninja -C "$BUILD" install
