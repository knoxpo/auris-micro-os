#!/bin/bash
# Builds one ESP32 example and runs it in Espressif's emulator instead of on the board, behind the
# Auris bootloader. Takes no lock and needs no board. Same usage as run.sh:
#   emulator.sh <example> <seconds at most> [stop text]
# For example: emulator.sh kernel-test 60 "kernel tests done"
# AURIS_PROFILE chooses the profile, as in run.sh. It fails if anything beyond that is written,
# except for the volumes of volume-test, and those in the storage.lock of an example.
# A result from here never counts as a result of the hardware. `setup.sh emulator` gets the
# emulator.
set -euo pipefail
cd "$(dirname "$0")/.."
. scripts/env.sh
[ $# -ge 2 ] && [ -d "examples/esp32/$1" ] || {
  echo "usage: emulator.sh <example> <seconds> [stop text], with one of:" $(ls examples/esp32) >&2
  exit 2
}
qemu=$QEMU_FOLDER/qemu/bin/qemu-system-xtensa
"$qemu" --version 2>/dev/null | grep -qF "(esp_develop_${QEMU_VERSION/-/_})" || {
  echo "no emulator of version $QEMU_VERSION here. Run: scripts/setup.sh emulator" >&2
  exit 1
}
package=example-esp32-$1
choose_layout
build_esp32 -p auris-bootloader-esp32 -p "$package" $layout_args
built=target/esp32/xtensa-esp32-none-elf/release
out=target/flash/emulator-$1
scripts/flash_file.sh "$built/auris-bootloader-esp32" "$built/$package" 0.0.1 "$out"
# Only this one writes to the volumes behind Micro. It checks by itself that nothing else changes.
size=$(of_layout size)
if [ "$1" = volume-test ]; then
  size=$(of_layout visible)
elif [ -f "examples/esp32/$1/storage.lock" ] && [ "$size" -lt "$(of_layout visible)" ]; then
  # The volumes lie one behind the other.
  size=$((size + 1024 * $(awk -F '"' '/start =/ { sum += $4 } END { print sum + 0 }' "examples/esp32/$1/storage.lock")))
fi
exec /usr/bin/python3 -I scripts/emulator.py "$qemu" "$out/all.img" "$size" "${@:2}"
