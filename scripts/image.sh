#!/bin/bash
# Builds the bootloader and two versions of the bare-start example into target/flash. Never touches a board.
#   0.1.0 works and confirms itself. 0.2.0 hangs on purpose, so the bootloader goes back.
# AURIS_PROFILE chooses the profile, as in run.sh.
set -euo pipefail
cd "$(dirname "$0")/.."
. scripts/env.sh
choose_layout
[ "$layout" != nano ] || { echo "Nano has one slot, so it cannot show an update that goes back" >&2; exit 2; }
out=target/flash
mkdir -p "$out"
build() {
  cargo +esp build --locked --release --target xtensa-esp32-none-elf -Zbuild-std=core,alloc \
    --target-dir target/esp32 -p auris-bootloader-esp32 $layout_args "$@"
}
header=$(of_layout header_kib)
image() {
  espflash save-image --chip esp32 --flash-mode dio --flash-freq 40mhz --flash-size $((header / 1024))mb \
    --ignore-app-descriptor "target/esp32/xtensa-esp32-none-elf/release/$1" "$out/$2" >/dev/null
}

build
image auris-bootloader-esp32 boot.bin
build -p example-esp32-bare-start
image example-esp32-bare-start good.bin
build -p example-esp32-bare-start --features fail-trial
image example-esp32-bare-start bad.bin

pack select a 0 "$out/select-a.bin"
pack select b 1 "$out/select-b.bin"

# One file per step. The first holds the whole profile, so that nothing old is left in it.
pack flash "$layout" "$out/boot.bin" "$out/good.bin" 0.1.0 "$out/start.img"
size=$(of_layout size)
choice=$(of_layout slot_choice)
dd if=/dev/zero bs=4096 count=$((size / 4096)) 2>/dev/null | LC_ALL=C tr '\0' '\377' >"$out/first.img"
dd if="$out/start.img" of="$out/first.img" conv=notrunc 2>/dev/null
dd if="$out/select-a.bin" of="$out/first.img" bs=4096 seek=$((choice / 4096)) conv=notrunc 2>/dev/null
# The update: the whole of slot B with its record in place.
pack slot "$layout" b "$out/bad.bin" 0.2.0 "$out/update.img"
ls -l "$out"
echo "profile $layout. To see it on the board: 0.1.0 starts and confirms itself, then 0.2.0 hangs and 0.1.0 returns"
echo "  scripts/flash.sh 0 $out/first.img && scripts/listen.sh 15"
printf '  AFTER=no-reset scripts/flash.sh %s %s/update.img && scripts/flash.sh %#x %s/select-b.bin && RESET=0 scripts/listen.sh 40\n' \
  "$(of_layout slot_b)" "$out" $((choice + 4096)) "$out"
