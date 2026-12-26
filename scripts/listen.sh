#!/bin/bash
# Resets the board and prints its serial output. Usage: listen.sh <seconds> [stop text]
# Set RESET=0 to listen without a reset. PORT chooses the board if there are several.
# HOST names another Python script next to this one to talk to the board instead.
set -uo pipefail
# Take the board, unless the caller already has it.
if [ -z "${AURIS_BOARD_TAKEN:-}" ]; then exec "$(dirname "$0")/board.sh" "$0" "$@"; fi
. "$(dirname "$0")/env.sh"
find_port && check_port || exit 1
exec /usr/bin/python3 -I "$(dirname "$0")/${HOST:-serial_log.py}" "$port" "${RESET:-1}" "$@"
