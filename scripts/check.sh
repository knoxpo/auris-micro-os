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
    /usr/bin/python3 -I scripts/board_test.py
}
riscv() {
  cargo build --locked --release -p auris-kernel -p auris-boot -p auris-crash --target "$RISCV_TARGET" --target-dir target/riscv
}
esp32() {
  # Every crate in the workspace, except the tools for this computer.
  cargo +esp build --locked --release --workspace --exclude auris-pack --exclude auris-cli \
    --target xtensa-esp32-none-elf -Zbuild-std=core,alloc --target-dir target/esp32 &&
    refuses_unoptimised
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

# A project made by `auris new`, outside this repository. The compiled packages stay in target/,
# and the project gets the same folder every time, so that the next run is quick.
project() {
  local target=$PWD/target/project out folder
  out=${TMPDIR:-/tmp}
  out=${out%/}/auris-check-$(cksum <<<"$PWD" | cut -d' ' -f1)
  folder=$out/device
  cargo build --locked -p auris-cli --target-dir target/host &&
    rm -rf "$out" && mkdir "$out" &&
    (cd "$out" && "$OLDPWD/target/host/debug/auris" new device --profile micro \
      --target esp32-wroom-32 --os-path "$OLDPWD") &&
    (cd "$folder" && export CARGO_TARGET_DIR=$target && cargo build --release &&
      cargo check --all-targets --locked) &&
    no_paths "$target/xtensa-esp32-none-elf/release/device" &&
    rm -rf "$out"
}
# A program must not hold the paths of the computer that built it.
no_paths() {
  local path
  LC_ALL=C grep -qaF "hello, running for" "$1" || { echo "$1 is not the hello program"; return 1; }
  for path in "$HOME" "$PWD" auris-check- .cargo/registry; do
    if LC_ALL=C grep -aoF -m1 -- "$path" "$1"; then
      echo "$1 contains a path of this computer"
      return 1
    fi
  done
}

host >target/logs/host.log 2>&1 & host_pid=$!
riscv >target/logs/riscv.log 2>&1 & riscv_pid=$!
esp32 >target/logs/esp32.log 2>&1 & esp32_pid=$!
project >target/logs/project.log 2>&1 & project_pid=$!

status=0
report() {
  if wait "$2"; then echo "ok    $1"; else echo "FAIL  $1"; tail -40 "target/logs/$1.log"; status=1; fi
}
report host "$host_pid"
report riscv "$riscv_pid"
report esp32 "$esp32_pid"
report project "$project_pid"
exit $status
