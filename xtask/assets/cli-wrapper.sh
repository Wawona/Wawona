#!/bin/sh
@MARKER@
export WAWONA_CLI_APP="@APP@"
export WAWONA_CLI_NAME="@NAME@"
# shellcheck source=/dev/null
. "@ENV_SH@"
exec "$WAWONA_CLI_BIN" "$@"
