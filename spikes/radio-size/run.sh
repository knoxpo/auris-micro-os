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
pack flash micro "$out/boot.bin" "$image" 0.0.1 "$out/all.img"
scripts/board.sh bash -c 'scripts/flash.sh 0 "$1" && scripts/listen.sh "${@:2}"' radio-size \
  "$out/all.img" "${@:2}" | LC_ALL=C tr -cd "\11\12\40-\176"
