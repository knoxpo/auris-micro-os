#!/bin/bash
# Runs examples/esp32/light-sleep-test: light sleep in the idle time. Deadlines, the clock, wake locks, the
# supervisor, a version on trial, and `auris inspect power`. Usage:
#   light_sleep_test.sh emulator      in Espressif's emulator. Needs no board. The emulator cannot sleep, so
#                                     waiting takes the place of sleep. The rest is as on a chip, also that the
#                                     clock stands still meanwhile. Its pins cannot wake anything
#   light_sleep_test.sh board         on the board, for about 15 minutes. PORT chooses it if there are several.
#                                     It needs nobody and no wires: it compares the clock with that of the
#                                     computer, and wakes the chip over the cable. The last line says if all
#                                     passed
#   light_sleep_test.sh board night   the same, but it sleeps for 8 hours. The computer has to stay awake
# AURIS_PROFILE chooses the profile, as in run.sh.
# On the board, it writes the bootloader, the program and the slot choice.
set -euo pipefail
cd "$(dirname "$0")/.."
. scripts/env.sh
[[ "$*" =~ ^(emulator|board|board night)$ ]] || {
  echo "usage: light_sleep_test.sh emulator, or light_sleep_test.sh board [night]" >&2
  exit 2
}
choose_layout
built=target/esp32/xtensa-esp32-none-elf/release
work=$PWD/target/light-sleep-test/$1/$layout
rm -rf "$work"
mkdir -p "$work"
# Usage: make <name> [feature of the example]
make() {
  build_esp32 -p auris-bootloader-esp32 -p example-esp32-light-sleep-test $layout_args \
    ${2:+--features "example-esp32-light-sleep-test/$2"}
  scripts/flash_file.sh "$built/auris-bootloader-esp32" "$built/example-esp32-light-sleep-test" 0.0.1 "$work/$1"
}
# Slot A as an update that has not confirmed itself yet. Nano has no trials.
trial() {
  local choice
  if choice=$(of_layout slot_choice) && [ -n "$choice" ]; then
    mkdir "$work/trial"
    /usr/bin/python3 -I scripts/on_trial.py "$work/tests/all.img" "$choice" "$work/trial/all.img"
  fi
}
cargo build --quiet --locked --target-dir target/host -p auris-cli
auris=$PWD/target/host/debug/auris
if [ "$1" = emulator ]; then
  make tests pretended-sleep
  trial
  # An ordinary program must not try to sleep in the emulator.
  make real
  exec /usr/bin/python3 -I scripts/light_sleep_test.py emulator "$auris" "$work" \
    "$QEMU_FOLDER/qemu/bin/qemu-system-xtensa" "$(of_layout size)"
fi
make tests ${2:+night}
trial
make hang hang
find_port
# Nobody else gets the board in between.
AURIS_AGENT=${AURIS_AGENT:-light_sleep_test.sh} exec scripts/board.sh /usr/bin/python3 -I \
  scripts/light_sleep_test.py board "$auris" "$work" "$port" "${2:-short}"
