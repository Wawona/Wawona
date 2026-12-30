#!/bin/sh
# Verify an externally installed wwn-mcp venv without running pip from Wawona
# (keeps `cargo xtask verify no-python` green). External setup docs:
# https://wawona.io/docs/contributor/wwn-mcp/
set -eu
VENV="${WWN_MCP_VENV:-$HOME/.local/venvs/wwn-mcp}"
BIN="$VENV/bin/wwn-mcp"

if [ -x "$BIN" ]; then
  "$BIN" search --help >/dev/null
  echo "ok wwn-mcp=$BIN"
  exit 0
fi

echo "wwn-mcp not found at $BIN." >&2
echo "Install externally per https://wawona.io/docs/contributor/wwn-mcp/ and re-run this check." >&2
exit 1
