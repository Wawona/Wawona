#!/bin/sh
# Windows libwayland-client 1.24.0. Does not replace recipes/build/wayland.sh.
set -eu
ROOT=$(CDPATH= cd -- "$(dirname "$0")/../.." && pwd)
PREFIX=${PORTS_PREFIX:-$ROOT/prefixes/wayland-windows-1.24.0}
BUILD=${PORTS_BUILD:-$ROOT/build/wayland-windows-1.24.0}
SRC=${PORTS_SRC_WORK:-$ROOT/cache/work/wayland-windows-1.24.0}
TARBALL="$ROOT/cache/wayland-1.24.0.tar.xz"
URL="https://gitlab.freedesktop.org/wayland/wayland/-/releases/1.24.0/downloads/wayland-1.24.0.tar.xz"
SHA=82892487a01ad67b334eca83b54317a7c86a03a89cfadacfef5211f11a5d0536
PATCH="$ROOT/patches/wayland-windows/wayland-1.24.0-windows-client-transport.patch"

if [ ! -f "$TARBALL" ]; then
	mkdir -p "$ROOT/cache"
	curl -fsSL -o "$TARBALL" "$URL"
fi
echo "$SHA  $TARBALL" | sha256sum -c -
rm -rf "$SRC"
mkdir -p "$SRC"
tar -xf "$TARBALL" -C "$SRC" --strip-components=1
patch -d "$SRC" -p1 < "$PATCH"
meson setup "$BUILD" "$SRC" --prefix="$PREFIX" -Dtests=false -Ddocumentation=false -Ddtd_validation=false
ninja -C "$BUILD"
ninja -C "$BUILD" install
