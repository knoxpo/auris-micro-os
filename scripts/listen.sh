#!/bin/bash
# Resets the board and prints its serial output. Usage: listen.sh <seconds> [stop text]
# Set RESET=0 to listen without a reset. PORT chooses the board if there are several.
set -uo pipefail
. "$(dirname "$0")/env.sh"
find_port || exit 1
exec /usr/bin/python3 -I "$(dirname "$0")/serial_log.py" "$port" "${RESET:-1}" "$@"
