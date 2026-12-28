#!/bin/bash
# Signed start on a real board: on, off, and what it refuses. Usage: signed_start_board.sh
# ERASES flash from 0 to the end of slot A. It changes no fuse, and ends with signed start off.
# The keys are only for this run, and stay in target/. Only for the profile micro.
# Its last line is "signed start board tests done, all passed".
set -euo pipefail
cd "$(dirname "$0")/.."
if [ -z "${AURIS_BOARD_TAKEN:-}" ] && [ "${1:-}" != ready ]; then
  # Build before taking the board.
  . scripts/env.sh
  work=$PWD/target/signed-start-board
  rm -rf "$work/device" "$work/own" "$work/other" "$work/none"
  mkdir -p "$work/none"
  cargo build --quiet --locked -p auris-cli -p auris-pack --target-dir target/host
  (repo=$PWD; cd "$work" && "$repo/target/host/debug/auris" new device --profile micro --target esp32-wroom-32 --os-path "$repo" >/dev/null)
  for name in own other; do
    (repo=$PWD; cd "$work/device" && AURIS_HOME=$work/$name "$repo/target/host/debug/auris" start-key >/dev/null)
  done
  exec scripts/board.sh "$0" ready
fi
. scripts/env.sh
find_port
check_port
work=$PWD/target/signed-start-board
export CARGO_TARGET_DIR=$work/target
exec /usr/bin/python3 -I scripts/signed_start_board.py "$port" "$PWD/target/host/debug/auris" "$work/device" "$work"
