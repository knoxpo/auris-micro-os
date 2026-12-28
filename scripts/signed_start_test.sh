#!/bin/bash
# Signed start, and the secure boot of the chip, in Espressif's emulator. Usage: signed_start_test.sh
#
# Layer 1 is the check of our bootloader: on, off, and off again. Layer 2 is the check of the chip's ROM
# on the bootloader, which fuses turn on. Here the fuses are a file of the emulator. This script has
# no mode for a board, and nothing in it can write the fuses of one.
# The keys are only for this run, and stay in target/. AURIS_PROFILE chooses the profile, as in run.sh.
# Its last line is "signed start tests done in the emulator, not on hardware, all passed".
set -euo pipefail
cd "$(dirname "$0")/.."
. scripts/env.sh
[ $# -eq 0 ] || { echo "usage: signed_start_test.sh" >&2; exit 2; }
choose_layout
qemu=$QEMU_FOLDER/qemu/bin/qemu-system-xtensa
if ! "$qemu" --version >/dev/null 2>&1; then
  echo "no emulator here. Run: scripts/setup.sh emulator" >&2
  exit 1
fi

work=$PWD/target/signed-start/$layout
rm -rf "$work"
mkdir -p "$work"
for name in own other; do
  (umask 077 && openssl genpkey -quiet -algorithm RSA -pkeyopt rsa_keygen_bits:3072 -out "$work/$name.pem")
done
cargo build --quiet --locked --target-dir target/host -p auris-pack

built=target/esp32/xtensa-esp32-none-elf/release
build() { # [option], for the bootloader
  cargo +esp build --quiet --locked --release --target xtensa-esp32-none-elf -Zbuild-std=core,alloc \
    --target-dir target/esp32 -p auris-bootloader-esp32 $layout_args "$@"
}
build -p example-esp32-hello
scripts/flash_file.sh "$built/auris-bootloader-esp32" "$built/example-esp32-hello" 0.0.1 "$work/off"
for name in own other; do
  AURIS_START_KEY=$(pack start-key "$work/$name.pem") \
    build --features auris-bootloader-esp32/signed-start
  scripts/flash_file.sh "$built/auris-bootloader-esp32" "$built/example-esp32-hello" 0.0.1 "$work/$name"
done
# Leaves the usual bootloader for whoever comes next.
build

facts=("$layout" "$(of_layout size)" "$(of_layout slot_a)")
[ "$layout" = nano ] || facts+=("$(of_layout slot_b)" "$(of_layout slot_choice)")
exec /usr/bin/python3 -I scripts/signed_start_test.py "$qemu" target/host/debug/auris-pack "$work" "${facts[@]}"
