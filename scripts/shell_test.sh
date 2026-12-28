#!/bin/bash
# Runs examples/esp32/shell-test, sends commands to its shell with the real `auris` command, in frames, and
# as somebody types them, and measures what the shell costs. Then the same with examples/esp32/apps, which
# has two apps with a command of the same name. Usage:
#   shell_test.sh emulator      in Espressif's emulator. Needs no board
#   shell_test.sh board         on the board. PORT chooses it if there are several. It needs nobody, and ends
#                               by itself after at most 20 minutes, once the program is built and no other
#                               script has the board. The last line says if all passed
#   shell_test.sh size          only builds, and compares with the same program without a shell
# AURIS_PROFILE chooses the profile, as in run.sh.
# On the board, it writes the bootloader, the program and an empty slot choice, as run.sh does, once for each
# program. `apps` stays there.
set -euo pipefail
cd "$(dirname "$0")/.."
. scripts/env.sh
[[ $# -eq 1 && $1 =~ ^(emulator|board|size)$ ]] || { echo "usage: shell_test.sh emulator|board|size" >&2; exit 2; }
choose_layout
if [ "$1" = board ]; then
  find_port
  export port
fi
built=target/esp32/xtensa-esp32-none-elf/release
work=$PWD/target/shell-test/$layout
rm -rf "$work"
mkdir -p "$work"
size=$(ls "$HOME"/.rustup/toolchains/esp/xtensa-esp-elf/*/xtensa-esp-elf/bin/xtensa-esp32-elf-size | head -1)
# Usage: make <name> [option for Cargo]
make() {
  build_esp32 -p auris-bootloader-esp32 -p example-esp32-shell-test $layout_args "${@:2}"
  cp "$built/example-esp32-shell-test" "$work/$1.elf"
  scripts/flash_file.sh "$built/auris-bootloader-esp32" "$work/$1.elf" 0.0.1 "$work/$1"
}
make without --no-default-features
make with
if [ "$1" != size ]; then
  cargo build --quiet --locked --target-dir target/host -p auris-cli
  auris=$PWD/target/host/debug/auris
fi
# What a program takes: the file in flash, and the parts of memory.
for name in without with; do
  "$size" -A "$work/$name.elf" | awk -v name="$name" -v file="$(wc -c <"$work/$name/app.bin")" '
    $1 ~ /^\.iram/ || $1 == ".vectors" { code += $2 }
    $1 == ".data" || $1 == ".bss" { data += $2 }
    END { printf "%s: %d bytes of flash, %d of instruction memory, %d of data memory\n", name, file, code, data }'
done | tee "$work/size.txt"
awk '{ flash[NR] = $2; code[NR] = $6; data[NR] = $10 } END {
  printf "the shell: %d bytes of flash, %d of instruction memory, %d of data memory, with its stack and a second one of 4096\n",
    flash[2] - flash[1], code[2] - code[1], data[2] - data[1] }' "$work/size.txt"
# Both with what is not part of the size: a crash, commands, and two apps.
two() {
  make test --features example-esp32-shell-test/crash-once,example-esp32-shell-test/commands
  build_esp32 -p auris-bootloader-esp32 -p example-esp32-apps $layout_args
  scripts/flash_file.sh "$built/auris-bootloader-esp32" "$built/example-esp32-apps" 0.0.1 "$work/apps"
}
case $1 in
  emulator)
    # Slot A as an update that has not confirmed itself yet. Nano has no trials.
    on_trial=
    if choice=$(of_layout slot_choice) && [ -n "$choice" ]; then
      on_trial=$work/on-trial.img
      /usr/bin/python3 -I scripts/on_trial.py "$work/with/all.img" "$choice" "$on_trial"
    fi
    two
    /usr/bin/python3 -I scripts/shell_test.py "$auris" "$work/test/all.img" "$work/apps/all.img" \
      "$QEMU_FOLDER/qemu/bin/qemu-system-xtensa" "$(of_layout size)" "$on_trial"
    ;;
  board)
    two
    # Nobody else gets the board in between.
    AURIS_AGENT=${AURIS_AGENT:-shell_test.sh} scripts/board.sh /usr/bin/python3 -I scripts/shell_test.py \
      "$auris" "$work/test/all.img" "$work/apps/all.img" "$port"
    ;;
esac
