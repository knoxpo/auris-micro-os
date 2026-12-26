#!/bin/bash
# Builds one ESP32 example, writes it to slot A behind the Auris bootloader, and shows
# its output. Erases the slot choice, so the bootloader falls back to slot A every time.
# Usage: run.sh <example> <seconds to listen> [stop text]
# For example: run.sh kernel-test 30 "kernel tests done"
# PORT chooses the board if there are several.
set -euo pipefail
cd "$(dirname "$0")/.."
. scripts/env.sh
[ $# -ge 2 ] && [ -d "examples/esp32/$1" ] || {
  echo "usage: run.sh <example> <seconds> [stop text], with one of:" $(ls examples/esp32) >&2
  exit 2
}
package=example-esp32-$1
find_port
out=target/flash/run
mkdir -p "$out"
cargo +esp build --locked --release --target xtensa-esp32-none-elf -Zbuild-std=core,alloc \
  --target-dir target/esp32 -p auris-bootloader-esp32 -p "$package"
save() {
  espflash save-image --chip esp32 --flash-mode dio --flash-freq 40mhz --flash-size 4mb \
    "${@:3}" "target/esp32/xtensa-esp32-none-elf/release/$1" "$out/$2" >/dev/null
}
save auris-bootloader-esp32 boot.bin --ignore-app-descriptor
save "$package" app.bin
cargo run --quiet --locked --target-dir target/host -p auris-pack -- \
  record "$out/app.bin" 0.0.1 "$out/record.bin"
# Everything up to the end of slot A.
dd if=/dev/zero bs=4096 count=256 2>/dev/null | LC_ALL=C tr '\0' '\377' >"$out/all.img"
put() { dd if="$out/$2" of="$out/all.img" bs=4096 seek=$(($1 / 4096)) conv=notrunc 2>/dev/null; }
put 0x1000 boot.bin
put 0x20000 app.bin
put 0xFF000 record.bin
# Nobody else gets the board between writing and listening.
# Reset noise is not valid text, so keep only printable characters.
scripts/board.sh bash -c 'scripts/flash.sh 0 "$1" && scripts/listen.sh "${@:2}"' "run.sh $1" \
  "$out/all.img" "${@:2}" | LC_ALL=C tr -cd "\11\12\40-\176"
