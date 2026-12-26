#!/bin/bash
# Runs a command while no other agent uses the test board. Waits for its turn if needed.
# Usage: board.sh <command> [arguments], or board.sh alone to see who has the board.
# Set AURIS_AGENT to the name that others should see.
set -euo pipefail
if [ $# -gt 0 ] && [ -n "${AURIS_BOARD_TAKEN:-}" ]; then exec "$@"; fi
here=$(cd "$(dirname "$0")" && pwd)
# All worktrees of this repository share this folder.
shared=$(git -C "$here" rev-parse --path-format=absolute --git-common-dir)
exec /usr/bin/python3 -I "$here/board.py" "$shared/auris-board" "$@"
