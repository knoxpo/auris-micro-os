#!/bin/bash
# Tests on the host, builds for RISC-V and the ESP32, and builds a new project, side by side.
# Never touches a board.
set -uo pipefail
cd "$(dirname "$0")/.."
. scripts/env.sh
mkdir -p target/logs

host() {
  cargo fmt --all --check &&
    cargo clippy --locked --all-targets --features auris-kernel/trace --target-dir target/host -- -D warnings &&
    cargo test --locked --features auris-kernel/trace --target-dir target/host &&
    cargo test --locked -p auris-kernel --features near-wraps --target-dir target/host &&
    # The part of the bench without a chip. Its program does not build here.
    rustc --edition 2024 --test -D warnings examples/esp32/bench/src/states.rs -o target/host/bench-states &&
    target/host/bench-states &&
    /usr/bin/python3 -I scripts/board_test.py &&
    /usr/bin/python3 -I scripts/stress_test.py
}
riscv() {
  cargo build --locked --release -p auris-kernel -p auris-boot -p auris-crash \
    -p auris-adc-voltage -p auris-gpio-button -p auris-gpio-led -p auris-mock-indicator -p auris-vl53l0x \
    --target "$RISCV_TARGET" --target-dir target/riscv
}
esp32() {
  # Every crate in the workspace, except the tools for this computer.
  cargo +esp build --locked --release --workspace --exclude auris-pack --exclude auris-cli --exclude auris-board \
    --target xtensa-esp32-none-elf -Zbuild-std=core,alloc --target-dir target/esp32 &&
    refuses_unoptimised &&
    scripts/own_code.sh
}
# Without optimisation, flash access would hang the chip, so such a build has to stop.
refuses_unoptimised() {
  local out
  out=$(cargo +esp build --locked -p auris-chip-esp32 --target xtensa-esp32-none-elf \
    -Zbuild-std=core --target-dir target/esp32 2>&1)
  if [ $? -eq 0 ] || ! grep -qF "Auris does not run without optimisation" <<<"$out"; then
    echo "$out"
    echo "a build of auris-chip-esp32 without optimisation did not stop with its message"
    return 1
  fi
}

host >target/logs/host.log 2>&1 & host_pid=$!
riscv >target/logs/riscv.log 2>&1 & riscv_pid=$!
esp32 >target/logs/esp32.log 2>&1 & esp32_pid=$!
scripts/project_test.sh >target/logs/project.log 2>&1 & project_pid=$!

status=0
report() {
  if wait "$2"; then echo "ok    $1"; else echo "FAIL  $1"; tail -40 "target/logs/$1.log"; status=1; fi
}
report host "$host_pid"
report riscv "$riscv_pid"
report esp32 "$esp32_pid"
report project "$project_pid"
exit $status
