#!/bin/bash
# Resets the board and prints its serial output. Usage: listen.sh <seconds> [stop text]
# Set RESET=0 to listen without a reset.
set -uo pipefail
port=${PORT:-/dev/cu.usbserial-0001}
exec /usr/bin/python3 -I "$(dirname "$0")/serial_log.py" "$port" "${RESET:-1}" "$@"
