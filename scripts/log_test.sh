#!/bin/bash
# Runs examples/esp32/log-test, compares what the real `auris monitor` shows with what the program has
# written, and measures what a message costs. Usage:
#   log_test.sh emulator      in Espressif's emulator. Needs no board. Its times are not those of the chip
#   log_test.sh board         on the board. PORT chooses it if there are several. It needs nobody, and ends by
#                             itself after at most 3 minutes, once the program is built and no other script has
#                             the board. The last line says if all passed
#   log_test.sh size          only builds, and compares 20 messages as a log, as text, and without them
# AURIS_PROFILE chooses the profile, as in run.sh.
# On the board, it writes the bootloader, the program and an empty slot choice, as run.sh does.
set -euo pipefail
cd "$(dirname "$0")/.."
. scripts/env.sh
[[ $# -eq 1 && $1 =~ ^(emulator|board|size)$ ]] || { echo "usage: log_test.sh emulator|board|size" >&2; exit 2; }
choose_layout
if [ "$1" = board ]; then
  find_port
  export port
fi
built=target/esp32/xtensa-esp32-none-elf/release
work=$PWD/target/log-test/$layout
rm -rf "$work"
mkdir -p "$work/texts"
# Usage: make <name> [option for Cargo]
make() {
  build_esp32 -p auris-bootloader-esp32 -p example-esp32-log-test $layout_args "${@:2}"
  cp "$built/example-esp32-log-test" "$work/$1.elf"
  scripts/flash_file.sh "$built/auris-bootloader-esp32" "$work/$1.elf" 0.0.1 "$work/$1"
}
if [ "$1" = size ]; then
  size=$(ls "$HOME"/.rustup/toolchains/esp/xtensa-esp-elf/*/xtensa-esp-elf/bin/xtensa-esp32-elf-size | head -1)
  make none --no-default-features
  make print --no-default-features --features example-esp32-log-test/print
  make log --no-default-features --features example-esp32-log-test/log
  for name in none print log; do
    "$size" -A "$work/$name.elf" | awk -v name="$name" -v file="$(wc -c <"$work/$name/app.bin")" '
      $1 ~ /^\.iram/ || $1 == ".vectors" { code += $2 }
      $1 == ".data" || $1 == ".bss" { data += $2 }
      $1 == ".auris_log" { texts = $2 }
      END { printf "%s: %d bytes of flash, %d of instruction memory, %d of data memory, %d of texts on the computer\n", name, file, code, data, texts }'
  done | tee "$work/size.txt"
  awk '{ flash[NR] = $2; code[NR] = $6; data[NR] = $10 } END { for (n = 2; n <= 3; n++)
    printf "%s, 20 messages: %d bytes of flash, %d of instruction memory, %d of data memory\n",
      (n == 2 ? "as text" : "as a log"), flash[n] - flash[1], code[n] - code[1], data[n] - data[1] }' "$work/size.txt"
  exit
fi
make test
pack log "$work/test.elf" "$work/test/app.bin" "$work/texts"
cargo build --quiet --locked --target-dir target/host -p auris-cli
auris=$PWD/target/host/debug/auris
if [ "$1" = emulator ]; then
  /usr/bin/python3 -I scripts/log_test.py "$auris" "$work/test/all.img" "$work/texts" \
    "$QEMU_FOLDER/qemu/bin/qemu-system-xtensa" "$(of_layout size)"
else
  # Nobody else gets the board in between.
  AURIS_AGENT=${AURIS_AGENT:-log_test.sh} scripts/board.sh /usr/bin/python3 -I scripts/log_test.py \
    "$auris" "$work/test/all.img" "$work/texts" "$port"
fi
