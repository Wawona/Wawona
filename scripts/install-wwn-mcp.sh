#!/bin/sh
# Native wwn-mcp setup lives in the external wwn-mcp repository so Wawona stays
# free of Python build/install scripts (enforced by `cargo xtask verify no-python`).
set -eu
echo "Wawona does not install Python packages from repository scripts." >&2
echo "Follow https://wawona.io/docs/contributor/wwn-mcp/ from your external wwn-mcp checkout." >&2
exit 1
