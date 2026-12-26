#!/bin/bash
# Runs the benchmark on the board and stores the results in benchmarks/, with the build ID
# and the settings that they depend on. PORT chooses the board if there are several.
set -euo pipefail
cd "$(dirname "$0")/.."
. scripts/env.sh
# A "-dirty" at the end means that the source differs from that commit.
AURIS_BUILD_ID=$(git describe --always --dirty --abbrev=12)
export AURIS_BUILD_ID
mkdir -p target/logs benchmarks
log=target/logs/benchmark.log
scripts/run.sh benchmark 60 "benchmark done" >"$log" 2>&1 || { tail -20 "$log"; exit 1; }
out=benchmarks/esp32-$AURIS_BUILD_ID.txt
{
  LC_ALL=C grep -a '^settings' "$log"
  echo "settings compiler: $(rustc +esp --version)"
  grep -E '^esp-hal = ' Cargo.toml | sed 's/^/settings /'
  sed -n '/^\[profile.release/,$p' Cargo.toml | grep -vE '^#|^$' | sed 's/^/settings /'
  LC_ALL=C grep -a '^result' "$log"
  scripts/memory.sh benchmark | grep '^result'
} >"$out"
cat "$out"
echo "stored in $out"
