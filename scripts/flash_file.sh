#!/bin/bash
# Makes the file that belongs at the start of the ESP32's flash: bootloader, program and its
# record. The slot choice is empty, so the bootloader falls back to slot A every time.
# Usage: flash_file.sh <compiled bootloader> <compiled program> <version> <folder>
# The result is <folder>/all.img. Never touches a board.
set -euo pipefail
cd "$(dirname "$0")/.."
. scripts/env.sh
[ $# -eq 4 ] || { echo "usage: flash_file.sh <bootloader> <program> <version> <folder>" >&2; exit 2; }
out=$4
mkdir -p "$out"
save() {
  espflash save-image --chip esp32 --flash-mode dio --flash-freq 40mhz --flash-size 4mb \
    "${@:3}" "$1" "$out/$2" >/dev/null
}
save "$1" boot.bin --ignore-app-descriptor
save "$2" app.bin
cargo run --quiet --locked --target-dir target/host -p auris-pack -- \
  record "$out/app.bin" "$3" "$out/record.bin"
# Everything up to the end of slot A.
dd if=/dev/zero bs=4096 count=256 2>/dev/null | LC_ALL=C tr '\0' '\377' >"$out/all.img"
put() { dd if="$out/$2" of="$out/all.img" bs=4096 seek=$(($1 / 4096)) conv=notrunc 2>/dev/null; }
put 0x1000 boot.bin
put 0x20000 app.bin
put 0xFF000 record.bin
