#!/bin/bash
# Builds the bootloader and two versions of the bare-start example into target/flash. Never touches a board.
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

build -p auris-bootloader-esp32
image auris-bootloader-esp32 boot.bin --ignore-app-descriptor
build -p example-esp32-bare-start
image example-esp32-bare-start good.bin
build -p example-esp32-bare-start --features fail-trial
image example-esp32-bare-start bad.bin

pack record "$out/good.bin" 0.1.0 "$out/good-record.bin"
pack record "$out/bad.bin" 0.2.0 "$out/bad-record.bin"
pack select a 0 "$out/select-a.bin"
pack select b 1 "$out/select-b.bin"
ls -l "$out"

# One file per test, so a single write sets up the whole board.
fill() {
  dd if=/dev/zero bs=1024 count=2048 2>/dev/null | LC_ALL=C tr '\0' '\377' >"$1"
}
put() { dd if="$out/$3" of="$1" bs=4096 seek=$(($2 / 4096)) conv=notrunc 2>/dev/null; }
fill "$out/first.img"
put "$out/first.img" 0x1000 boot.bin
put "$out/first.img" 0x10000 select-a.bin
put "$out/first.img" 0x20000 good.bin
put "$out/first.img" 0xFF000 good-record.bin
# The update: slot B with its record in place, up to the end of the slot.
dd if="$out/first.img" bs=4096 skip=256 count=224 of="$out/update.img" 2>/dev/null
dd if="$out/bad.bin" of="$out/update.img" conv=notrunc 2>/dev/null
dd if="$out/bad-record.bin" of="$out/update.img" bs=4096 seek=223 conv=notrunc 2>/dev/null
