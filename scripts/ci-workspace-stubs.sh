#!/usr/bin/env bash
# Gate: packages + Verification before `cargo xtask deps get` / `cargo test`.
# Optional ./coreutils must exist so root Cargo.toml metadata parses.
set -euo pipefail
REPO="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
exec "${REPO}/scripts/wawona-bridge/ci-workspace-stubs.sh"