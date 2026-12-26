#!/bin/bash
# Adds up the static memory of a built ESP32 example: the kernel, the start-up code, and every
# stack.
# Usage: memory.sh <example>
set -euo pipefail
cd "$(dirname "$0")/.."
. scripts/env.sh
elf=target/esp32/xtensa-esp32-none-elf/release/example-esp32-${1:?usage: memory.sh <example>}
[ -f "$elf" ] || { echo "build it first: $elf" >&2; exit 1; }
nm=$(ls "$HOME"/.rustup/toolchains/esp/xtensa-esp-elf/*/xtensa-esp-elf/bin/xtensa-esp32-elf-nm | head -1)
"$nm" -S -C -t d "$elf" | awk '
  # Data in RAM: initialised (d) or zero (b). Fields: address, size, type, name.
  $3 !~ /^[dDbB]$/ { next }
  { size = $2; name = $0; sub(/^[^ ]+ [^ ]+ [^ ]+ /, "", name) }
  name ~ /STACKS?$/ { stacks += size; printf "stack  %7d  %s\n", size, name; next }
  name ~ /auris_kernel/ { kernel += size; printf "kernel %7d  %s\n", size, name }
  name ~ /auris_(runtime|chip|start)/ { start += size; printf "start  %7d  %s\n", size, name }
  END {
    printf "result kernel RAM without stacks: %d bytes%s\n", kernel, (kernel <= 4096 ? ", target met" : ", TARGET MISSED")
    printf "result start-up code RAM without stacks: %d bytes\n", start
    printf "result stacks: %d bytes\n", stacks
  }'
