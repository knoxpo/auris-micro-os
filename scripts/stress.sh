#!/bin/bash
# Runs the stress test on the board and stores what it found.
# Usage: stress.sh minute [seed]      one minute, then each fault on purpose. About 3 minutes.
#        stress.sh <seconds> [seed]   one long run, such as 86400 for the 24 hours of K-02.
# AURIS_PROFILE chooses the profile, as in run.sh.
# The result is pass, fail or inconclusive, and only a pass ends without an error. It goes to
# target/stress, or to benchmarks for 24 hours, which need a committed source.
# The board is taken for all of that time. Keep the Mac on power, with its lid open.
set -euo pipefail
cd "$(dirname "$0")/.."
. scripts/env.sh
seed=${2:-1}
[[ "${1:-} $seed" =~ ^(minute|[1-9][0-9]*)\ [0-9]+$ ]] || {
  echo "usage: stress.sh minute|<seconds> [seed]" >&2
  exit 2
}
# A "-dirty" at the end means that the source differs from that commit.
AURIS_BUILD_ID=$(git describe --always --dirty --abbrev=12)
export AURIS_BUILD_ID
if [ "$1" = minute ]; then arguments="60 faults"; else arguments=$1; fi
folder=target/stress
if [ "$1" != minute ] && [ "$1" -ge 86400 ]; then
  folder=benchmarks
  if [[ $AURIS_BUILD_ID = *-dirty ]]; then
    echo "commit first: the result of a long run must name its exact source" >&2
    exit 1
  fi
fi
choose_layout
find_port
mkdir -p target/logs "$folder"
cargo +esp build --locked --release --target xtensa-esp32-none-elf -Zbuild-std=core,alloc \
  --target-dir target/esp32 -p auris-bootloader-esp32 -p example-esp32-stress-test $layout_args
built=target/esp32/xtensa-esp32-none-elf/release
out=target/flash/stress
scripts/flash_file.sh "$built/auris-bootloader-esp32" "$built/example-esp32-stress-test" 0.0.1 "$out"
# Never the name of an earlier run, whose failure would be lost.
name=stress-$1-${AURIS_PROFILE:+$layout-}$AURIS_BUILD_ID-seed-$seed-$(date +%Y%m%d-%H%M%S)
echo "raw output: target/logs/$name.log, result: $folder/$name.txt"
# Without caffeinate the Mac would fall asleep. Nobody else gets the board until all is done.
export HOST=stress.py
exec caffeinate -ims scripts/board.sh bash -c 'scripts/flash.sh 0 "$1" && scripts/listen.sh "${@:2}"' \
  "stress.sh $1" "$out/all.img" "$AURIS_BUILD_ID" "$seed" "target/logs/$name.log" \
  "$folder/$name.txt" $arguments
