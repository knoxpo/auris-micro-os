#!/bin/bash
# Writes one image made by measure.sh to the board and shows its output. It starts from slot A
# behind the Auris bootloader, so none of Espressif's bootloader is needed.
# Usage: run.sh <image> <seconds to listen> [stop text]
set -euo pipefail
image=$(cd "$(dirname "${1:?usage: run.sh <image> <seconds> [stop text]}")" && pwd)/$(basename "$1")
cd "$(dirname "$0")/../.."
. scripts/env.sh
out=target/flash/radio-size
mkdir -p "$out"
cargo +esp build --quiet --locked --release --target xtensa-esp32-none-elf \
  -Zbuild-std=core,alloc --target-dir target/esp32 -p auris-bootloader-esp32
espflash save-image --chip esp32 --flash-mode dio --flash-freq 40mhz --flash-size 4mb \
  --ignore-app-descriptor target/esp32/xtensa-esp32-none-elf/release/auris-bootloader-esp32 \
  "$out/boot.bin" >/dev/null
cargo run --quiet --locked --target-dir target/host -p auris-pack -- \
  record "$image" 0.0.1 "$out/record.bin"
# Everything up to the end of slot A, as in scripts/run.sh.
dd if=/dev/zero bs=4096 count=256 2>/dev/null | LC_ALL=C tr '\0' '\377' >"$out/all.img"
put() { dd if="$2" of="$out/all.img" bs=4096 seek=$(($1 / 4096)) conv=notrunc 2>/dev/null; }
put 0x1000 "$out/boot.bin"
put 0x20000 "$image"
put 0xFF000 "$out/record.bin"
scripts/board.sh bash -c 'scripts/flash.sh 0 "$1" && scripts/listen.sh "${@:2}"' radio-size \
  "$out/all.img" "${@:2}" | LC_ALL=C tr -cd "\11\12\40-\176"
