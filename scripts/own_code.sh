#!/bin/bash
# Checks that the bootloader and the programs on our own start-up code hold no Espressif
# package. Looks at the resolved packages, at the names in each program, and at the link map
# of bare-start. Never touches a board.
set -euo pipefail
cd "$(dirname "$0")/.."
. scripts/env.sh
release=target/esp32/xtensa-esp32-none-elf/release
nm=$(ls "$HOME"/.rustup/toolchains/esp/xtensa-esp-elf/*/xtensa-esp-elf/bin/xtensa-esp32-elf-nm | head -1)
# Everything else is refused, so a new package has to be added here on purpose.
allowed='^(auris-[a-z0-9-]+|example-esp32-[a-z-]+|sha2|digest|block-buffer|crypto-common|hybrid-array|typenum|cfg-if)$'
espressif='esp_(hal|println|backtrace|bootloader|rom|sync|config|metadata|radio|rtos|phy|wifi|alloc|storage)|xtensa_lx|(^|[^_a-z])esp32::|[^0-9]5esp32'
fail() { echo "$1" >&2; exit 1; }

# A new name for the map each time, so Cargo cannot skip the link and leave an old map.
mkdir -p target/logs
map=$PWD/target/logs/bare-start-$$.map
trap 'rm -f "$map"' EXIT
AURIS_LINK_MAP=$map cargo +esp build --locked --release --target xtensa-esp32-none-elf \
  -Zbuild-std=core,alloc --target-dir target/esp32 \
  -p auris-bootloader-esp32 -p example-esp32-bare-start -p example-esp32-start-test

for package in auris-bootloader-esp32 example-esp32-bare-start example-esp32-start-test; do
  packages=$(cargo tree --locked -p "$package" --target xtensa-esp32-none-elf -e normal,build --prefix none |
    awk '{ print $1 }' | sort -u)
  others=$(grep -vE "$allowed" <<<"$packages" || true)
  [ -z "$others" ] || fail "$package depends on: $others"
  names=$("$nm" -C "$release/$package")
  grep -qw _start <<<"$names" || fail "$package has no _start, so this check cannot read it"
  others=$(grep -E "$espressif" <<<"$names" || true)
  [ -z "$others" ] || fail "$package contains: $others"
  echo "$package: $(wc -l <<<"$packages" | tr -d ' ') packages, none from Espressif"
done

# The linker read these files, and nothing else.
files=$(awk '$1 == "LOAD" { print $2 }' "$map")
[ -n "$files" ] || fail "the link map of bare-start names no files"
others=$(grep -vE '/(example_esp32_bare_start\.[^/]*\.o|libcompiler_builtins-[^/]*\.rlib)$' <<<"$files" || true)
[ -z "$others" ] || fail "bare-start is linked with: $others"
others=$(grep -E "$espressif" "$map" || true)
[ -z "$others" ] || fail "the link map of bare-start names: $others"
echo "bare-start: linked from our own code and Rust's compiler_builtins only"
