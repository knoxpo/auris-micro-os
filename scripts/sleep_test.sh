#!/bin/bash
# Runs examples/esp32/sleep-test: deep sleep by time and by a pin, the data that survives, a version on
# trial, a request for an update, and a program that is damaged while the device sleeps. Usage:
#   sleep_test.sh emulator      in Espressif's emulator. Needs no board. The emulator cannot sleep, so a restart
#                               takes the place of sleep: pretended sleep, in the program and in the bootloader
#   sleep_test.sh board         on the board, for about 20 minutes. PORT chooses it if there are several. It
#                               needs nobody and no wires, and compares each wake-up with the clock of the
#                               computer. The last line says if all passed
#   sleep_test.sh board night   the same, but it sleeps and wakes for 8 hours. The computer has to stay awake
# AURIS_PROFILE chooses the profile, as in run.sh.
# On the board, it writes the bootloader, both slots and the slot choice.
set -euo pipefail
cd "$(dirname "$0")/.."
. scripts/env.sh
[[ "$*" =~ ^(emulator|board|board night)$ ]] || {
  echo "usage: sleep_test.sh emulator, or sleep_test.sh board [night]" >&2
  exit 2
}
choose_layout
built=target/esp32/xtensa-esp32-none-elf/release
work=$PWD/target/sleep-test/$1/$layout
rm -rf "$work"
mkdir -p "$work"
pretended=
[ "$1" = board ] || pretended=pretended-sleep
# Usage: make <name> <feature of the example, or nothing> <pretended-sleep, or nothing>
make() {
  local features=()
  [ -z "$2" ] || features+=(--features "example-esp32-sleep-test/$2")
  [ -z "$3" ] || features+=(--features "auris-bootloader-esp32/$3,example-esp32-sleep-test/$3")
  build_esp32 -p auris-bootloader-esp32 -p example-esp32-sleep-test $layout_args ${features[@]+"${features[@]}"}
  scripts/flash_file.sh "$built/auris-bootloader-esp32" "$built/example-esp32-sleep-test" 0.0.1 "$work/$1"
}
make tests "" "$pretended"
make damaged damaged "$pretended"
# Slot A as an update that has not confirmed itself yet. Nano has no trials and takes no updates.
if [ "$layout" != nano ]; then
  make plain plain "$pretended"
  mkdir "$work/trial"
  /usr/bin/python3 -I scripts/on_trial.py "$work/plain/all.img" "$(of_layout slot_choice)" "$work/trial/all.img"
  make update update "$pretended"
  # The same program in both slots. The one in slot A gets damaged. And that one without anything in slot B, where
  # the board can still have a program that would start in its place.
  mkdir "$work/other"
  /usr/bin/python3 -I - "$work/damaged/all.img" "$(of_layout slot_a)" "$(of_layout slot_b)" "$work/other/all.img" <<'END'
import sys
flash, a, b = open(sys.argv[1], "rb").read(), int(sys.argv[2], 0), int(sys.argv[3], 0)
assert a < len(flash) <= b
open(sys.argv[4], "wb").write(flash.ljust(b, b"\xff") + flash[a:])
open(sys.argv[1], "wb").write(flash.ljust(b + 4096, b"\xff"))
END
fi
if [ "$1" = emulator ]; then
  # An ordinary program has to notice that the emulator cannot sleep. The one for the board also shows here that its
  # stacks are large enough.
  make real "" ""
  make core1 second-core "$pretended"
  exec /usr/bin/python3 -I scripts/sleep_test.py emulator "$work" \
    "$QEMU_FOLDER/qemu/bin/qemu-system-xtensa" "$(of_layout size)"
fi
make off off ""
[ "$layout" != micro ] || make large large ""
find_port
# Nobody else gets the board while it sleeps.
exec scripts/board.sh /usr/bin/python3 -I scripts/sleep_test.py board "$work" "$port" "${2:-short}"
