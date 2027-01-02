#!/bin/bash
# Runs examples/esp32/schedule-test: sleep that no program asks for. After a time without use, at a time of day, and
# three nights of one minute in which the device goes off and comes on, while the clock is moved forward and back.
# Then `auris inspect power`. Usage:
#   schedule_test.sh emulator      in Espressif's emulator, for about 12 minutes. Needs no board. The emulator cannot
#                                  sleep, so waiting takes the place of light sleep, and a restart that of deep sleep.
#                                  Its pins cannot wake anything
#   schedule_test.sh board         on the board, for about 12 minutes. PORT chooses it if there are several. It needs
#                                  nobody and no wires, and compares the nights with the clock of the computer. The
#                                  last line says if all passed
#   schedule_test.sh board night   the same, and then one night of 8 hours. The computer has to stay awake
#   schedule_test.sh emulator timed-wake, or board timed-wake
#                                  other tests, for about 2 minutes: a wake-up by time that is not use
# AURIS_PROFILE chooses the profile, as in run.sh.
# On the board, it writes the bootloader, the program and the slot choice.
set -euo pipefail
cd "$(dirname "$0")/.."
. scripts/env.sh
[[ "$*" =~ ^(emulator|board|board night|(emulator|board) timed-wake)$ ]] || {
  echo "usage: schedule_test.sh emulator [timed-wake], or schedule_test.sh board [night|timed-wake]" >&2
  exit 2
}
choose_layout
built=target/esp32/xtensa-esp32-none-elf/release
work=$PWD/target/schedule-test/$1${2:+-$2}/$layout
rm -rf "$work"
mkdir -p "$work"
name=example-esp32-schedule-test
features=()
[ "$1" = board ] || features+=(--features "auris-bootloader-esp32/pretended-sleep,$name/pretended-sleep")
[ -z "${2:-}" ] || features+=(--features "$name/$2")
build_esp32 -p auris-bootloader-esp32 -p "$name" $layout_args ${features[@]+"${features[@]}"}
scripts/flash_file.sh "$built/auris-bootloader-esp32" "$built/$name" 0.0.1 "$work"
cargo build --quiet --locked --target-dir target/host -p auris-cli
auris=$PWD/target/host/debug/auris
if [ "$1" = emulator ]; then
  exec /usr/bin/python3 -I scripts/schedule_test.py emulator "$auris" "$work" \
    "$QEMU_FOLDER/qemu/bin/qemu-system-xtensa" "$(of_layout size)" "${2:-short}"
fi
find_port
# Nobody else gets the board while it sleeps.
AURIS_AGENT=${AURIS_AGENT:-schedule_test.sh} exec scripts/board.sh /usr/bin/python3 -I \
  scripts/schedule_test.py board "$auris" "$work" "$port" "${2:-short}"
