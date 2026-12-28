#!/bin/bash
# U-04: both slots are damaged, and `auris ota recover` brings the device back. In Nano, there is
# one slot. The device gets the project of `auris new`, once behind the real bootloader.
#   recovery_test.sh emulator   in Espressif's emulator, also with noise, a serial line that closes
#                               and an emulator that is ended in the middle
#   recovery_test.sh signed-start
#                               in the emulator with signed start on, where an unsigned program is
#                               refused and a signed one brings the device back
#   recovery_test.sh board      on the board, with a transfer that is stopped on the way.
#                               ERASES flash from 0 to the end of the last slot
# Its last line is "recovery tests done, all passed". AURIS_PROFILE chooses the profile, as in
# run.sh, and PORT the board if there are several.
set -euo pipefail
cd "$(dirname "$0")/.."
. scripts/env.sh
where=${1:-}
case $where in
  emulator | signed-start | board) ;;
  *) echo "usage: recovery_test.sh emulator|signed-start|board" >&2; exit 2 ;;
esac
choose_layout
repo=$PWD
auris=$repo/target/host/debug/auris
out=$repo/target/recovery/$layout
runs="hello, running for"
qemu=$QEMU_FOLDER/qemu/bin/qemu-system-xtensa
if [ "$where" != board ] && ! "$qemu" --version >/dev/null 2>&1; then
  echo "no emulator here. Run: scripts/setup.sh emulator" >&2
  exit 1
fi

case $layout in
  lite-1m) profile=(lite --flash-size 1MB) ;;
  lite-512k) profile=(lite --flash-size 512KB) ;;
  *) profile=("$layout") ;;
esac
cargo build --locked -p auris-cli -p auris-pack --target-dir target/host
rm -rf "$out/device"
mkdir -p "$out"
(cd "$out" && "$auris" new device --profile "${profile[@]}" --target esp32-wroom-32 --os-path "$repo")
export CARGO_TARGET_DIR=$out/target
(cd "$out/device" && "$auris" build)
built=$CARGO_TARGET_DIR/auris
unset CARGO_TARGET_DIR

if [ "$where" = signed-start ]; then
  # A new key, only for this run. The last build has no signature, because the key came later.
  export AURIS_HOME=$out/auris-home
  rm -rf "$AURIS_HOME"
  (cd "$out/device" && "$auris" start-key)
  id=$(pack start-key "$AURIS_HOME/keys/device.start.pem")
  elf=target/esp32/xtensa-esp32-none-elf/release/auris-bootloader-esp32
  AURIS_START_KEY=$id cargo +esp build --quiet --locked --release --target xtensa-esp32-none-elf \
    -Zbuild-std=core,alloc --target-dir target/esp32 -p auris-bootloader-esp32 $layout_args \
    --features auris-bootloader-esp32/signed-start
  scripts/flash_file.sh "$elf" "$out/target/xtensa-esp32-none-elf/release/device" 0.1.0 "$out/signed-start"
  export CARGO_TARGET_DIR=$out/target
  exec /usr/bin/python3 -I scripts/recovery_test.py signed-start "$qemu" "$auris" "$out/device" \
    "$built/flash.bin" "$out/signed-start/all.img" "$(of_layout size)" "$(of_layout slot_a)" 0 "$runs"
fi

# The same program in every slot, with one wrong bit in each sector, so all of it has to be sent. Its
# record says that it is as long as a program may be, and both slots were selected and confirmed. So
# the bootloader has to read as much as it ever does before it waits, and its watchdog runs already.
slots=(a)
[ "$layout" = nano ] || slots+=(b)
command cp -f "$built/flash.bin" "$out/damaged.img"
for slot in "${slots[@]}"; do
  pack slot "$layout" "$slot" "$built/app.bin" 0.1.0 "$out/slot.img"
  choice=
  if [ "$layout" != nano ]; then
    [ "$slot" = a ] && number=0 || number=1
    pack select "$slot" "$number" "$out/select.bin"
    choice=$(($(of_layout slot_choice) + number * 4096))
  fi
  /usr/bin/python3 -I - "$out" "$(($(of_layout "slot_$slot")))" "$built/app.bin" "$(of_layout program_limit)" $choice <<'END'
import os, sys, zlib
folder, start, longest = sys.argv[1], int(sys.argv[2]), int(sys.argv[4])
slot = bytearray(open(f"{folder}/slot.img", "rb").read())
for at in range(100, os.path.getsize(sys.argv[3]), 4096):
    slot[at] ^= 0x10
record = len(slot) - 4096
slot[record + 12:record + 16] = longest.to_bytes(4, "little")
slot[record + 56:record + 60] = zlib.crc32(slot[record:record + 56]).to_bytes(4, "little")
flash = bytearray(open(f"{folder}/damaged.img", "rb").read().ljust(start, b"\xff"))
flash[start:start + len(slot)] = slot
if len(sys.argv) == 6:
    choice = int(sys.argv[5])
    selected = bytearray(open(f"{folder}/select.bin", "rb").read()[:32])
    selected[20:28] = bytes(8)  # Tried and confirmed.
    flash[choice:choice + 32] = selected
open(f"{folder}/damaged.img", "wb").write(flash)
END
done
slot_size=$(stat -f %z "$out/slot.img" 2>/dev/null || stat -c %s "$out/slot.img")
export CARGO_TARGET_DIR=$out/target

facts=("$auris" "$out/device" "$built/flash.bin" "$out/damaged.img" "$(of_layout size)"
  "$(of_layout slot_a)" "$slot_size" "$runs")
if [ "$where" = emulator ]; then
  exec /usr/bin/python3 -I scripts/recovery_test.py emulator "$qemu" "${facts[@]}"
fi
find_port
# Nobody else gets the board between writing and testing.
exec scripts/board.sh bash -c 'scripts/flash.sh 0 "$1" && exec /usr/bin/python3 -I scripts/recovery_test.py board "${@:2}"' \
  "recovery_test.sh board" "$out/damaged.img" "$port" "${facts[@]}"
