#!/bin/sh
# Reproducible native wwn-mcp install (no Nix). Idempotent.
set -eu
VENV="${WWN_MCP_VENV:-$HOME/.local/venvs/wwn-mcp}"
ROOT=$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)
SRC="${WWN_MCP_SRC:-$ROOT/../wwn-mcp}"
PYTHON="${WWN_MCP_PYTHON:-/usr/bin/python3}"

if [ ! -f "$SRC/pyproject.toml" ]; then
  echo "missing wwn-mcp checkout at $SRC (set WWN_MCP_SRC)" >&2
  exit 1
fi

if [ ! -x "$VENV/bin/python3" ]; then
  "$PYTHON" -m venv "$VENV"
  "$VENV/bin/pip" install -U pip wheel setuptools
fi

"$VENV/bin/pip" install -e "$SRC[all]"
ln -sf "$ROOT/scripts/wwn-mcp" "$HOME/.local/bin/wwn-mcp" 2>/dev/null || true
echo "ok venv=$VENV"
"$ROOT/scripts/wwn-mcp" search --help >/dev/null
echo "ok launcher scripts/wwn-mcp"