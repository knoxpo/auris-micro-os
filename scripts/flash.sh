#!/bin/bash
# Writes one file to the board at an offset. Tries again when the USB link times out.
# Usage: flash.sh <offset> <file>. PORT chooses the board if there are several.
set -uo pipefail
. "$(dirname "$0")/env.sh"
find_port || exit 1
for try in 1 2 3; do
  if out=$(espflash write-bin --chip esp32 --port "$port" --non-interactive --baud 460800 --after "${AFTER:-hard-reset}" "$1" "$2" 2>&1); then
    echo "wrote $2 at $1"
    exit 0
  fi
  echo "try $try failed: $(grep -m1 -E 'Error|×' <<<"$out")" >&2
done
exit 1
