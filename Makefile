# Wawona host-Wayland tip (virland-shaped automation).
# Mac tip is nix-less. Prefer `cargo xtask …` for gates and ship.

UNAME_S := $(shell uname -s)

.PHONY: all host guest proof bench gfx-status smoke clean \
	gate-macos gate-ios gate-android gate-linux gate-web \
	start-host start-guest

ifeq ($(UNAME_S),Darwin)
all: host proof
else
all: guest
endif

# --- host (macOS) -------------------------------------------------------------

host:
	cargo build --manifest-path crates/wawona-bridge/Cargo.toml --release
	cargo build --manifest-path xtask/Cargo.toml --release

# --- guest (Linux / container) ------------------------------------------------

guest:
	cargo build --manifest-path crates/wawona-guest-agent/Cargo.toml --release

# --- proof / bench (fail closed) ----------------------------------------------

proof:
	cargo xtask proof mac-rootless

bench:
	cargo xtask bench mac-present

gfx-status:
	cargo xtask gfx status

smoke: host
	./scripts/wawona-bridge/smoke-host.sh

start-host:
	./scripts/wawona-bridge/start-host.sh

start-guest:
	./scripts/wawona-bridge/start-guest.sh

# --- per-product compile / link gates ----------------------------------------

gate-macos:
	cargo xtask gate macos

gate-ios:
	cargo xtask gate ios

gate-android:
	cargo xtask gate android

gate-linux:
	cargo xtask gate linux

gate-web:
	cargo xtask gate web

clean:
	rm -rf crates/wawona-bridge/target crates/wawona-guest-agent/target \
		/tmp/wawona-bridge.sock /tmp/wawona-bridge.pool /tmp/wawona-freshness.done
