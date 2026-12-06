#!/usr/bin/env bash
# Gate: host-Wayland Linux job. Cargo still parses the root package manifest;
# optional ./coreutils path dep must exist. Real tree comes from deps get src.
set -euo pipefail
REPO="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
STUB="$REPO/coreutils"
if [[ -f "$STUB/Cargo.toml" && -f "$REPO/.deps/src/coreutils/Cargo.toml" ]]; then
  exit 0
fi
mkdir -p "$STUB"
cat >"$STUB/Cargo.toml" <<'EOF'
[package]
name = "coreutils"
version = "0.0.0-bridge-ci-stub"
edition = "2021"

[lib]
path = "lib.rs"
EOF
echo '// ci stub; host-wayland bridge job does not build the wawona crate.' >"$STUB/lib.rs"