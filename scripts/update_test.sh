#!/bin/bash
# Signs releases of examples/esp32/update-test with keys made for this run, and sends them to the
# device over its serial line, with the real `auris` command. Usage:
#   update_test.sh emulator     in Espressif's emulator. Needs no board
#   update_test.sh board        on the board. PORT chooses it if there are several
# Another word after that runs other tests, with update_line.py between `auris` and the device:
#   load                        measures a transfer, sends one beside text without a pause, and floods the
#                               device with requests
#   resets [count]              resets the device at random moments of updates, 15 times without a count
#   cuts [count]                tells a person when to pull the USB cable and when to plug it in again, 6
#                               times without a count. Real power cuts, with power_cuts.py. In the emulator,
#                               a stand-in follows the messages. On the board, NO_PERSON=1 uses the reset
#                               line instead. Both test only the script
# AURIS_PROFILE chooses the profile: micro, lite-1m or lite-512k.
# On the board, it writes the bootloader, the program and an empty slot choice first, as run.sh does.
# The updates then erase only slot A, slot B, the slot choice and the progress of updates, and keep
# the security epoch in the settings.
set -euo pipefail
cd "$(dirname "$0")/.."
. scripts/env.sh
usage() { echo "usage: update_test.sh emulator|board [load | resets [count] | cuts [count]]" >&2; exit 2; }
[[ ${1:-} =~ ^(emulator|board)$ && ${2:-} =~ ^(load|resets|cuts)?$ && ${3:-1} =~ ^[1-9][0-9]*$ && $# -le 3 ]] || usage
mode=${2:-}
[ $# -lt 3 ] || [[ $mode =~ ^(resets|cuts)$ ]] || usage
resets=${3:-$([ "$mode" = cuts ] && echo 6 || echo 15)}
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
build() { # [feature]
  cargo +esp build --locked --release --target xtensa-esp32-none-elf -Zbuild-std=core,alloc \
    --target-dir target/esp32 -p auris-bootloader-esp32 -p example-esp32-update-test $layout_args \
    ${1:+--features example-esp32-update-test/$1}
}
release() { # <version>, of the last build
  scripts/flash_file.sh "$built/auris-bootloader-esp32" "$built/example-esp32-update-test" "$1" "$work/$1"
  "$auris" ota sign --product update-test --file "$work/$1/all.img" --out "$work/$1.ota" \
    --key "$work/keys/update-test.key"
}
case $mode in
  "")
    build
    release 0.0.1
    build second
    release 0.0.2
    build broken
    release 0.0.3
    build failing
    release 0.0.4
    build old-epoch
    release 0.0.5
    "$auris" ota sign --product other --file "$work/0.0.2/all.img" --out "$work/wrong-product.ota" \
      --key "$work/keys/update-test.key"
    ;;
  load)
    build loud
    release 0.0.3
    build second
    for version in 0.0.1 0.0.2 0.0.4 0.0.5; do release "$version"; done
    ;;
  resets | cuts)
    build second
    # Some more for cuts that come too late.
    for ((i = 1; i <= resets + 5; i++)); do release "0.0.$i"; done
    ;;
esac
"$auris" ota sign --product update-test --file "$work/0.0.2/all.img" --out "$work/wrong-key.ota" \
  --key "$work/keys/wrong.key"

SLOT_A=$(of_layout slot_a)
SLOT_B=$(of_layout slot_b)
export SLOT_A SLOT_B
test=(scripts/update_test.py)
[ -z "$mode" ] || test=(scripts/update_line.py "$mode" "$resets")
if [ "$1" = emulator ]; then
  /usr/bin/python3 -I "${test[@]}" "$auris" "$work" "$QEMU_FOLDER/qemu/bin/qemu-system-xtensa" "$(of_layout size)"
else
  # Nobody else gets the board in between.
  scripts/board.sh bash -c 'scripts/flash.sh 0 "$1/0.0.1/all.img" && . scripts/env.sh && check_port &&
    exec /usr/bin/python3 -I "${@:2}" "$port"' "update_test.sh $*" "$work" "${test[@]}" "$auris" "$work"
fi
