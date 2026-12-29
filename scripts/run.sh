#!/bin/bash
# Builds one ESP32 example, writes it to slot A behind the Auris bootloader, and shows
# its output. Erases the slot choice, so the bootloader falls back to slot A every time.
# Usage: run.sh <example> <seconds to listen> [stop text]
# For example: run.sh kernel-test 30 "kernel tests done"
# The first line it prints itself is the commit, for the log.
# PORT chooses the board if there are several. AURIS_PROFILE=lite-1m, lite-512k or nano uses the
# flash layout of Lite or Nano instead of Micro, with nothing beyond its 1 MiB, 512 KiB or 256 KiB.
# AURIS_FEATURES adds features, such as auris-kernel-esp32/second-core to run a test with that code in it.
set -euo pipefail
cd "$(dirname "$0")/.."
. scripts/env.sh
[ $# -ge 2 ] && [ -d "examples/esp32/$1" ] || {
  echo "usage: run.sh <example> <seconds> [stop text], with one of:" $(ls examples/esp32) >&2
  exit 2
}
package=example-esp32-$1
choose_layout
find_port
out=target/flash/run
build=$(git describe --always --dirty --abbrev=12)
cargo +esp build --locked --release --target xtensa-esp32-none-elf -Zbuild-std=core,alloc \
  --target-dir target/esp32 -p auris-bootloader-esp32 -p "$package" $layout_args ${AURIS_FEATURES:+--features "$AURIS_FEATURES"}
built=target/esp32/xtensa-esp32-none-elf/release
scripts/flash_file.sh "$built/auris-bootloader-esp32" "$built/$package" 0.0.1 "$out"
echo "$1, build $build"
# Nobody else gets the board between writing and listening.
# Reset noise is not valid text, so keep only printable characters.
scripts/board.sh bash -c 'scripts/flash.sh 0 "$1" && scripts/listen.sh "${@:2}"' "run.sh $1" \
  "$out/all.img" "${@:2}" | LC_ALL=C tr -cd "\11\12\40-\176"
