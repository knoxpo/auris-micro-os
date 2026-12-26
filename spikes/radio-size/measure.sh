#!/bin/bash
# Builds every variant at `s` and `z` and prints its size and static memory in bytes.
# Never touches a board. Usage: measure.sh [folder for builds and images]
set -euo pipefail
cd "$(dirname "$0")"
. ../../scripts/env.sh
out=${1:-target}
mkdir -p "$out/images"
bin=$(ls -d "$HOME"/.rustup/toolchains/esp/xtensa-esp-elf/*/xtensa-esp-elf/bin | head -1)

# measure <name> <level> <program> [features] [more cargo options]
measure() {
  # Separate folders, so that no build can reuse another one's program.
  local target=$out/$1-$2 dir=release
  [ "$2" = s ] || dir=release-z
  cargo +esp build --quiet --locked --profile "$dir" --bin "$3" --features "${4:-}" "${@:5}" \
    --target xtensa-esp32-none-elf -Zbuild-std=core,alloc --target-dir "$target"
  local elf=$target/xtensa-esp32-none-elf/$dir/$3 image=$out/images/$1-$2.bin
  espflash save-image --chip esp32 --flash-mode dio --flash-freq 40mhz --flash-size 4mb \
    "$elf" "$image" >/dev/null 2>&1
  "$bin/xtensa-esp32-elf-size" -A -d "$elf" | awk -v name="$1" -v opt="$2" -v image="$(wc -c <"$image")" '
    { s[$1] = $2 }
    END {
      printf "%-20s %-2s %8d %6.1f %8d %8d %8d %8d %8d\n", name, opt, image, image / 1024,
        s[".text"], s[".rodata"] + s[".rodata.wifi"] + s[".flash.appdesc"],
        s[".vectors"] + s[".rwtext"] + s[".rwtext.wifi"] + s[".rwtext.checked"],
        s[".data"] + s[".data.wifi"], s[".bss"] + s[".noinit"]
    }'
}

printf "%-20s %-2s %8s %6s %8s %8s %8s %8s %8s\n" variant opt image KiB text rodata iram data bss
for opt in s z; do
  profile=release; [ "$opt" = s ] || profile=release-z
  measure no-radio $opt hello
  # Espressif's example without pairing, and with it: the figure for roadmap item 0.6.
  measure example $opt ble ble
  measure example-pairing $opt ble pairing
  # What two more things would add: bonds kept in flash, and light sleep as in the original.
  # Both suspend the flash cache, so esp-hal's manual asks for level 2 or 3 for esp-hal itself.
  hal="profile.$profile.package.esp-hal.opt-level=2"
  measure with-flash-bonds $opt ble bond-store --config "$hal"
  measure with-light-sleep $opt ble pairing,light-sleep --config "$hal"
done
