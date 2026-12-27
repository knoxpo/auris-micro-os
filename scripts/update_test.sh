#!/bin/bash
# Signs releases of examples/esp32/update-test with keys made for this run, and sends them to the
# device over its serial line, with the real `auris` command. Usage:
#   update_test.sh emulator     in Espressif's emulator. Needs no board
#   update_test.sh board        on the board. PORT chooses it if there are several
# AURIS_PROFILE chooses the profile: micro, lite-1m or lite-512k.
# On the board, it writes the bootloader, the program and an empty slot choice first, as run.sh does.
# The updates then erase only slot A, slot B, the slot choice and the progress of updates.
set -euo pipefail
cd "$(dirname "$0")/.."
. scripts/env.sh
[ $# -eq 1 ] && [[ $1 =~ ^(emulator|board)$ ]] || { echo "usage: update_test.sh emulator|board" >&2; exit 2; }
choose_layout
[ "$layout" != nano ] || { echo "Nano has one slot, so a program there cannot update itself" >&2; exit 2; }
if [ "$1" = board ]; then
  find_port
  export port
fi

cargo build --quiet --locked --target-dir target/host -p auris-cli
auris=$PWD/target/host/debug/auris
work=$PWD/target/update-test/$layout
rm -rf "$work"
mkdir -p "$work"
# The keys are only for this run, and stay in the folder for builds.
(cd "$work" && for name in update-test wrong; do "$auris" ota key "$name" --file "$work/keys/$name.key"; done) \
  >"$work/keys.log"
export AURIS_UPDATE_KEY=$work/update-test.pub

built=target/esp32/xtensa-esp32-none-elf/release
make() { # <version> [feature]
  cargo +esp build --locked --release --target xtensa-esp32-none-elf -Zbuild-std=core,alloc \
    --target-dir target/esp32 -p auris-bootloader-esp32 -p example-esp32-update-test $layout_args \
    ${2:+--features example-esp32-update-test/$2}
  scripts/flash_file.sh "$built/auris-bootloader-esp32" "$built/example-esp32-update-test" "$1" "$work/$1"
  "$auris" ota sign --product update-test --file "$work/$1/all.img" --out "$work/$1.ota" \
    --key "$work/keys/update-test.key"
}
make 0.0.1
make 0.0.2 second
make 0.0.3 broken
"$auris" ota sign --product update-test --file "$work/0.0.2/all.img" --out "$work/wrong-key.ota" \
  --key "$work/keys/wrong.key"
"$auris" ota sign --product other --file "$work/0.0.2/all.img" --out "$work/wrong-product.ota" \
  --key "$work/keys/update-test.key"

if [ "$1" = emulator ]; then
  /usr/bin/python3 -I scripts/update_test.py "$auris" "$work" "$QEMU_FOLDER/qemu/bin/qemu-system-xtensa" "$(of_layout size)"
else
  # Nobody else gets the board in between.
  scripts/board.sh bash -c 'scripts/flash.sh 0 "$2/0.0.1/all.img" && . scripts/env.sh && check_port &&
    exec /usr/bin/python3 -I scripts/update_test.py "$1" "$2" "$port"' update_test.sh "$auris" "$work"
fi
