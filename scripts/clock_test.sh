#!/bin/bash
# Runs examples/esp32/clock-test: the time of day over the cable, from a stand-in for a network and from wrong
# sources, and through a restart, a crash and sleep. Usage:
#   clock_test.sh emulator     in Espressif's emulator. Needs no board. The emulator cannot sleep, so a restart
#                              takes the place of deep sleep, and waiting that of light sleep. It never loses its
#                              power, and its slow clock is exact, so drift does not show. A part of
#                              the test runs without the pace of this computer, to see how late waits end
#   clock_test.sh board        on the board, for about 5 minutes. PORT chooses it if there are several. It needs
#                              nobody and no wires, and compares with the clock of the computer
#   clock_test.sh board night  the same, and then it sleeps for 8 hours. The computer has to stay awake
# AURIS_PROFILE chooses the profile, as in run.sh.
# On the board, it writes the bootloader, slot A and the slot choice.
set -euo pipefail
cd "$(dirname "$0")/.."
. scripts/env.sh
[[ "$*" =~ ^(emulator|board|board night)$ ]] || {
  echo "usage: clock_test.sh emulator, or clock_test.sh board [night]" >&2
  exit 2
}
choose_layout
built=target/esp32/xtensa-esp32-none-elf/release
work=$PWD/target/clock-test/$1/$layout
rm -rf "$work"
mkdir -p "$work"
cargo build --quiet --locked --target-dir target/host -p auris-cli
# Usage: make <name> <features of the example> <feature of the bootloader, or nothing>
make() {
  local features=()
  [ -z "$2" ] || features+=(--features "example-esp32-clock-test/$2")
  [ -z "$3" ] || features+=(--features "auris-bootloader-esp32/$3")
  build_esp32 -p auris-bootloader-esp32 -p example-esp32-clock-test $layout_args ${features[@]+"${features[@]}"}
  scripts/flash_file.sh "$built/auris-bootloader-esp32" "$built/example-esp32-clock-test" 0.0.1 "$work/$1"
}
make shell shell ""
if [ "$1" = emulator ]; then
  make sleep pretended-sleep pretended-sleep
  exec /usr/bin/python3 -I scripts/clock_test.py emulator "$work" target/host/debug/auris \
    "$QEMU_FOLDER/qemu/bin/qemu-system-xtensa" "$(of_layout size)"
fi
make sleep sleep ""
find_port
# The program crashes once on purpose, if there is no crash record yet. So an old one has to go.
head -c "$(of_layout crash_records_size)" /dev/zero | tr '\0' '\377' >"$work/no-crashes.img"
# Nobody else gets the board while it sleeps.
exec scripts/board.sh bash -c 'AFTER=no-reset scripts/flash.sh "$1" "$2" && exec "${@:3}"' "clock_test.sh $*" \
  "$(of_layout crash_records)" "$work/no-crashes.img" /usr/bin/python3 -I scripts/clock_test.py board "$work" target/host/debug/auris "$port" "${2:-short}"
