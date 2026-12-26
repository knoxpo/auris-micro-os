#!/bin/bash
# Builds the bootloader and two firmware versions into target/flash. Never touches a board.
#   0.1.0 works and confirms itself. 0.2.0 hangs on purpose, so the bootloader goes back.
set -euo pipefail
cd "$(dirname "$0")/.."
. scripts/env.sh
out=target/flash
mkdir -p "$out"
build() {
  cargo +esp build --locked --release --target xtensa-esp32-none-elf -Zbuild-std=core,alloc \
    --target-dir target/esp32 "$@"
}
pack() { cargo run --quiet --locked --target-dir target/host -p auris-pack -- "$@"; }
image() {
  espflash save-image --chip esp32 --flash-mode dio --flash-freq 40mhz --flash-size 4mb \
    "${@:3}" "target/esp32/xtensa-esp32-none-elf/release/$1" "$out/$2" >/dev/null
}

build -p auris-esp32-boot
image auris-esp32-boot boot.bin --ignore-app-descriptor
build -p auris-esp32
image auris-esp32 good.bin
build -p auris-esp32 --features fail-trial
image auris-esp32 bad.bin

pack record "$out/good.bin" 0.1.0 "$out/good-record.bin"
pack record "$out/bad.bin" 0.2.0 "$out/bad-record.bin"
pack select a 0 "$out/select-a.bin"
pack select b 1 "$out/select-b.bin"
ls -l "$out"
