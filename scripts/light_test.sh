#!/bin/bash
# The same program file with two unlike light sensors, examples/light.rs, and another one with two unlike lights,
# examples/lamp.rs, in Espressif's emulator. It fails if the two examples for the sensors differ in more than the
# board file and the driver, or if one does not run to its end with the limits of its own driver. The emulator
# has no sensor and no LED, so this shows no light. Uses no board.
# Without the emulator, which `setup.sh emulator` gets, it says SKIPPED.
set -euo pipefail
cd "$(dirname "$0")/.."
. scripts/env.sh
a=examples/esp32/light-bh1750 b=examples/esp32/light-veml7700
fail() { echo "FAILED: $*"; exit 1; }

for file in Cargo.toml auris.toml build.rs; do
  cmp -s <(sed 's/veml7700/bh1750/g' "$b/$file") "$a/$file" || fail "$file of the two differs in more than the driver"
done
if ! "$QEMU_FOLDER/qemu/bin/qemu-system-xtensa" --version >/dev/null 2>&1; then
  echo "SKIPPED: the emulator is not installed, so the light sensors were not run"
  exit 0
fi
# Usage: run <example> <line of its limits>
run() {
  local out
  out=$(scripts/emulator.sh "$1" 60 "light done" 2>&1) || { echo "$out"; fail "$1 did not run"; }
  grep -qF "$2" <<<"$out" || { echo "$out"; fail "$1 does not say: $2"; }
  [ "$(grep -c "light value: " <<<"$out")" = 3 ] || { echo "$out"; fail "$1 did not measure three times"; }
}
run light-bh1750 "up to 27306 lx, one value in about 180 ms"
run light-veml7700 "up to 12351 lx, one value in about 263 ms"
# The emulator has no I2S, so lamp-strip runs only on a board.
for lamp in lamp-pin lamp-pwm; do
  out=$(scripts/emulator.sh "$lamp" 60 "lamp done" 2>&1) || { echo "$out"; fail "$lamp did not run"; }
  [ "$(grep -c "lamp is o" <<<"$out")" = 6 ] || { echo "$out"; fail "$lamp did not blink three times"; }
done
echo "light sensors and lights: one program for each kind ran with both in the emulator"
