#!/bin/bash
# Makes the file that belongs at the start of the ESP32's flash: bootloader, program and its
# record. The slot choice is empty, so the bootloader falls back to slot A every time.
# Usage: flash_file.sh <compiled bootloader> <compiled program> <version> <folder>
# AURIS_PROFILE says for which profile both were compiled, as in run.sh.
# The result is <folder>/all.img. Never touches a board.
set -euo pipefail
cd "$(dirname "$0")/.."
. scripts/env.sh
# Some commands fail without a word, such as one that the system kills.
set -E
trap 'code=$?; echo "flash_file.sh: this failed with $code: $BASH_COMMAND" >&2' ERR
[ $# -eq 4 ] || { echo "usage: flash_file.sh <bootloader> <program> <version> <folder>" >&2; exit 2; }
choose_layout
out=$4
mkdir -p "$out"
header=$(of_layout header_kib)
save() {
  espflash save-image --chip esp32 --flash-mode dio --flash-freq 40mhz --flash-size $((header / 1024))mb \
    --ignore-app-descriptor "$1" "$out/$2" >/dev/null
}
save "$1" boot.bin
program=$(pack seal "$2" "$out/app.elf")
save "$program" app.bin
pack flash "$layout" "$out/boot.bin" "$out/app.bin" "$3" "$out/all.img"
