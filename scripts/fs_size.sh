#!/bin/bash
# Shows how much code, RAM and stack the file system takes in an ESP32 program, for each group
# of calls, and at the end with volumes, the disks for RAM and flash, and the driver of the flash. The
# code has all of that, also what sits in instruction RAM, which has a column of its own. Only what
# every program with the `auris` package has anyway is left out. The stack is calculated: the frames of
# the deepest way through the functions, without those in the ROM of the chip. The groups in front of
# the last one leave out the disk too. In the last one, the deepest way through the disk is added.
# Usage: fs_size.sh [symbols]   (with `symbols` also the size of each function)
# Fails if a build fails, or if everything together is over the limit. Never touches a board.
set -euo pipefail
cd "$(dirname "$0")/.."
. scripts/env.sh
mkdir -p target
target=xtensa-esp32-none-elf
tools=$(ls -d "$HOME"/.rustup/toolchains/esp/xtensa-esp-elf/*/xtensa-esp-elf/bin | head -1)
elf=target/fs-size/$target/release/example-esp32-fs-size
limit=16384 goal=8192

# It waits for the disk most of the time, so only its size matters. When programs can use it, this
# goes to Cargo.toml and to the template of new projects, which have to be the same.
level=${FS_OPT_LEVEL:-z}

# Prints all code and constants of the program, what of it is in instruction RAM, what is in functions
# of auris-fs, and the stack.
measure() {
  cargo +esp build --locked --release --target $target -Zbuild-std=core,alloc \
    --config "profile.release.package.auris-fs.opt-level='$level'" \
    --target-dir target/fs-size -p example-esp32-fs-size --no-default-features ${1:+--features "$1"} 2>target/fs-size.log ||
    { cat target/fs-size.log >&2; return 1; }
  "$tools/xtensa-esp32-elf-size" -A "$elf" | awk '
    $1 ~ /iram|vectors/ { ram += $2 } $1 ~ /iram|vectors|text|rodata|\.data/ { sum += $2 }
    END { printf "%d %d ", sum, ram }' &&
    symbols -C | awk '/auris_fs/ && $3 ~ /[tT]/ { sum += $2 } END { printf "%d ", sum }' &&
    stack
}
symbols() { "$tools/xtensa-esp32-elf-nm" -S -t d "$@" "$elf"; }
# Each function starts with "entry a1, <frame>", and loads the address of each one that it calls. That
# does not show calls through `dyn`: of the disk for flash to the driver, and of the driver to what it
# does in a window. So these are added by name. A panic is not followed: it ends the program.
stack() {
  "$tools/xtensa-esp32-elf-objdump" -d "$elf" | awk '
    /^[0-9a-f]+ <.*>:$/ {
      f = $1; sub(/^0+/, "", f)
      if ($2 ~ /9panicking|_fail>/) ends[f] = 1
      if ($2 ~ /4disk4Disk/) { disks[f] = 1; if ($2 ~ /9FlashDisk/) to_driver[f] = 1 }
      else if ($2 ~ /13WindowedFlash6window/) window = f
      else if ($2 ~ /^<_RNCN.*13WindowedFlash/) work = work " " f
      else if ($2 ~ /13WindowedFlash.*5Flash/) driver = driver " " f
      else if ($2 ~ /auris_fs/ && $2 !~ /5flash9FlashDisk|6volume6Volume/) ours[f] = 1
    }
    $3 == "entry" { sub(/.*, /, ""); frame[f] = $0 + 0 }
    $3 == "l32r" && match($0, /\([0-9a-f]+ </) { calls[f] = calls[f] " " substr($0, RSTART + 1, RLENGTH - 3) }
    function depth(f, n,   list, i, most, d) {
      if (!(f in frame) || f in ends) return 0
      if (n > 40) { print "a circle of calls" > "/dev/stderr"; exit 1 }
      if (f in known) return known[f]
      split(calls[f], list, " ")
      for (i in list) if ((d = depth(list[i], n + 1)) > most) most = d
      return known[f] = frame[f] + most
    }
    END {
      for (f in to_driver) { calls[f] = calls[f] driver; found = 1 }
      if (found && (window == "" || work == "" || driver == "")) { print "no driver found" > "/dev/stderr"; exit 1 }
      if (window != "") calls[window] = calls[window] work
      for (f in ours) if ((d = depth(f, 0)) > most) most = d
      for (f in disks) if ((d = depth(f, 0)) > disk) disk = d
      print most + disk
    }'
}

# Not `read <<<"$(measure)"`: that hides a build that failed, and then everything takes 0 bytes.
sizes=$(measure "")
read -r empty empty_ram rest <<<"$sizes"
printf '%-42s %8s %11s %10s %7s\n' "calls" "all code" "of it, IRAM" "functions" "stack"
last=0
for group in "read:mount_read_only, get, read" "write:+ mount, format, put, append" "folders:+ folders, remove, list" "copy:+ copy, rename: all of files" "disks:+ volumes, disks, driver: everything"; do
  sizes=$(measure "${group%%:*}")
  read -r all ram functions deepest <<<"$sizes"
  last=$((all - empty))
  printf '%-42s %8d %11d %10d %7d\n' "${group#*:}" "$last" $((ram - empty_ram)) "$functions" "$deepest"
done
echo "goal $goal, limit $limit bytes of code"
symbols | awk '/FS_STATE/ { print "RAM for each volume:", $2 + 0 } /FS_FILE/ { print "RAM for each open file:", $2 + 0 }' | sort -r
if [ "${1:-}" = symbols ]; then
  symbols -C --size-sort -r | grep -E "auris_fs" | awk '{ $1 = ""; print }' | head -60
fi
[ "$last" -gt 0 ] || { echo "nothing was measured" >&2; exit 1; }
[ "$last" -le $limit ] || { echo "over the limit" >&2; exit 1; }
