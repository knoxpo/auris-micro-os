#!/bin/bash
# Shows how much code the file system takes in an ESP32 program, for each group of calls.
# Usage: fs_size.sh [symbols]   (with `symbols` also the size of each function)
# Never touches a board.
set -euo pipefail
cd "$(dirname "$0")/.."
. scripts/env.sh
target=xtensa-esp32-none-elf
tools=$(ls -d "$HOME"/.rustup/toolchains/esp/xtensa-esp-elf/*/xtensa-esp-elf/bin | head -1)
elf=target/fs-size/$target/release/example-esp32-fs-size
limit=16384 goal=8192

# Prints all code and constants of the program, and then what is in functions of auris-fs.
measure() {
  cargo +esp build --locked --release --target $target -Zbuild-std=core,alloc \
    --target-dir target/fs-size -p example-esp32-fs-size --no-default-features ${1:+--features "$1"} >&2 2>/dev/null
  "$tools/xtensa-esp32-elf-size" -A "$elf" | awk '$1 ~ /text|rodata|\.data|vectors/ { sum += $2 } END { printf "%d ", sum }'
  "$tools/xtensa-esp32-elf-nm" -S -C -t d "$elf" | awk '/auris_fs|example_esp32_fs_size::calls/ && $3 ~ /[tT]/ { sum += $2 } END { print sum + 0 }'
}

read -r empty rest <<<"$(measure "")"
printf '%-28s %10s %10s\n' "calls" "all code" "functions"
last=0
for group in "read:mount, read" "write:+ format, put, append" "folders:+ folders, remove, list" "copy:+ copy, rename (all)"; do
  read -r all functions <<<"$(measure "${group%%:*}")"
  last=$((all - empty))
  printf '%-28s %10d %10d\n' "${group#*:}" "$last" "$functions"
done
echo "goal $goal, limit $limit bytes"
if [ "${1:-}" = symbols ]; then
  "$tools/xtensa-esp32-elf-nm" -S -C -t d --size-sort -r "$elf" | grep -E "auris_fs|fs_size" | awk '{ $1 = ""; print }' | head -60
fi
[ "$last" -le $limit ] || { echo "over the limit" >&2; exit 1; }
