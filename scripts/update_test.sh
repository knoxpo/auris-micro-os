#!/bin/bash
# Signs releases of examples/esp32/update-test with keys made for this run, and sends them to the
# device over its serial line, with the real `auris` command. Usage:
#   update_test.sh emulator     in Espressif's emulator. Needs no board
#   update_test.sh board        on the board. PORT chooses it if there are several
#   update_test.sh emulator signed-start
#                               the same in the emulator with signed start on: the programs in the releases
#                               are signed for it, and one that is not is refused at its start
#   update_test.sh emulator shell
#   update_test.sh board shell  the same, but with a shell in the thread of the updates. The first version is a
#                               development build, so it is open. The releases run only what is signed
# Another word after that runs other tests, with update_line.py between `auris` and the device:
#   load                        measures a transfer, sends one beside text without a pause, and floods the
#                               device with requests
#   resets [count]              resets the device at random moments of updates, 15 times without a count
#   cuts [count]                tells a person when to pull the USB cable and when to plug it in again, 6
#                               times without a count. Real power cuts, with power_cuts.py. In the emulator,
#                               a stand-in follows the messages. On the board, NO_PERSON=1 uses the reset
#                               line instead. Both test only the script
# AURIS_PROFILE chooses the profile: micro, lite-1m or lite-512k.
# On the board, it writes the bootloader, the program and an empty slot choice first, as run.sh does, and
# zeros over the settings, so that no security epoch of an earlier run counts. The first start then has
# to erase all sectors of the settings, under the eyes of the supervisor.
# The updates themselves erase only slot A, slot B, the slot choice and the progress of updates, and
# keep the security epoch in the settings.
set -euo pipefail
cd "$(dirname "$0")/.."
. scripts/env.sh
usage() {
  echo "usage: update_test.sh emulator|board [load | resets [count] | cuts [count]], update_test.sh emulator signed-start, or update_test.sh emulator|board shell" >&2
  exit 2
}
[[ ${1:-} =~ ^(emulator|board)$ && ${2:-} =~ ^(load|resets|cuts|signed-start|shell)?$ && ${3:-1} =~ ^[1-9][0-9]*$ && $# -le 3 ]] || usage
mode=${2:-}
[ "$mode" != signed-start ] || [ "$1" = emulator ] || usage
[ $# -lt 3 ] || [[ $mode =~ ^(resets|cuts)$ ]] || usage
resets=${3:-$([ "$mode" = cuts ] && echo 6 || echo 15)}
choose_layout
[ "$layout" != nano ] || { echo "Nano has one slot, so a program there cannot update itself" >&2; exit 2; }
if [ "$1" = board ]; then
  find_port
  export port
fi

cargo build --quiet --locked --target-dir target/host -p auris-cli
auris=$PWD/target/host/debug/auris
work=$PWD/target/update-test/$layout
rm -rf "$work"
mkdir -p "$work"
# The keys are only for this run, and stay in the folder for builds.
(cd "$work" && for name in update-test wrong; do "$auris" ota key "$name" --file "$work/keys/$name.key"; done) \
  >"$work/keys.log"
export AURIS_UPDATE_KEY=$work/update-test.pub
# In the releases, everything else beside their own feature.
beside=() open=()
if [ "$mode" = shell ]; then
  # Where `auris shell` looks for it, by the name of the program.
  (cd "$work" && AURIS_HOME=$work/home "$auris" ota key update-test-shell --id 2) >>"$work/keys.log"
  export AURIS_SHELL_KEY=$work/update-test-shell.pub
  open=(--features example-esp32-update-test/shell)
  beside=(--features example-esp32-update-test/shell,example-esp32-update-test/pretend-noise,auris/shell-signed)
fi

built=target/esp32/xtensa-esp32-none-elf/release
build() { # [feature] [option for Cargo]
  build_esp32 -p auris-bootloader-esp32 -p example-esp32-update-test $layout_args \
    ${1:+--features example-esp32-update-test/$1} "${@:2}" ${beside[@]+"${beside[@]}"}
}
release() { # <version>, of the last build
  scripts/flash_file.sh "$built/auris-bootloader-esp32" "$built/example-esp32-update-test" "$1" "$work/$1"
  if [ "$mode" = signed-start ]; then
    pack sign "$layout" "$work/keys/start.pem" "$work/$1/app.bin" "$1" "$work/$1/signed.bin"
    pack flash "$layout" "$work/signed-start/boot.bin" "$work/$1/signed.bin" "$1" "$work/$1/all.img"
  fi
  "$auris" ota sign --product update-test --file "$work/$1/all.img" --out "$work/$1.ota" \
    --key "$work/keys/update-test.key"
}
if [ "$mode" = signed-start ]; then
  (umask 077 && openssl genpkey -quiet -algorithm RSA -pkeyopt rsa_keygen_bits:3072 -out "$work/keys/start.pem")
  build
  # By itself, so that the option does not reach the programs.
  AURIS_START_KEY=$(pack start-key "$work/keys/start.pem") build_esp32 -p auris-bootloader-esp32 \
    $layout_args --features auris-bootloader-esp32/signed-start
  scripts/flash_file.sh "$built/auris-bootloader-esp32" "$built/example-esp32-update-test" 0.0.1 "$work/signed-start"
fi
case $mode in
  "" | signed-start | shell)
    build
    release 0.0.1
    if [ "$mode" = shell ]; then
      releases=("${beside[@]}") beside=("${open[@]}")
      build
      beside=("${releases[@]}")
      scripts/flash_file.sh "$built/auris-bootloader-esp32" "$built/example-esp32-update-test" 0.0.1 "$work/with-shell"
      if out=$("$auris" ota sign --product update-test --file "$work/with-shell/all.img" \
        --out "$work/with-shell.ota" --key "$work/keys/update-test.key" 2>&1) || ! grep -qF "has a shell" <<<"$out"; then
        echo "$out"
        echo "FAILED: a release with an open shell was not refused" >&2
        exit 1
      fi
      # The device gets this one over the cable, as from `auris flash`.
      cp "$work/with-shell/all.img" "$work/0.0.1/all.img"
    fi
    build second
    release 0.0.2
    if [ "$mode" = signed-start ]; then
      # Signed as a release, but not for the start.
      mode='' release 0.0.6
      mv "$work/0.0.6.ota" "$work/unsigned.ota"
    fi
    build broken
    release 0.0.3
    build failing
    release 0.0.4
    build old-epoch
    release 0.0.5
    "$auris" ota sign --product other --file "$work/0.0.2/all.img" --out "$work/wrong-product.ota" \
      --key "$work/keys/update-test.key"
    ;;
  load)
    build loud
    release 0.0.3
    build second
    for version in 0.0.1 0.0.2 0.0.4 0.0.5; do release "$version"; done
    ;;
  resets)
    build second
    for ((i = 1; i <= resets + 5; i++)); do release "0.0.$i"; done
    ;;
  cuts)
    # Some more for cuts that come too late. Each has its number as the security epoch, and is also signed
    # as a later version, to see that nothing takes it after the next one.
    for ((i = 1; i <= resets + 5; i++)); do
      AURIS_UPDATE_EPOCH=$i build second
      release "0.0.$i"
      release 0.0.200
      mv "$work/0.0.200.ota" "$work/below-0.0.$((i + 1)).ota"
    done
    ;;
esac
"$auris" ota sign --product update-test --file "$work/0.0.2/all.img" --out "$work/wrong-key.ota" \
  --key "$work/keys/wrong.key"

SLOT_A=$(of_layout slot_a)
SLOT_B=$(of_layout slot_b)
export SLOT_A SLOT_B
test=(scripts/update_test.py)
[[ $mode =~ ^(signed-start|shell)?$ ]] || test=(scripts/update_line.py "$mode" "$resets")
if [ "$1" = emulator ]; then
  /usr/bin/python3 -I "${test[@]}" "$auris" "$work" "$QEMU_FOLDER/qemu/bin/qemu-system-xtensa" "$(of_layout size)"
else
  head -c "$(of_layout settings_size)" /dev/zero >"$work/no-settings.img"
  # Nobody else gets the board in between.
  scripts/board.sh bash -c 'AFTER=no-reset scripts/flash.sh "$2" "$1/no-settings.img" &&
    scripts/flash.sh 0 "$1/0.0.1/all.img" && . scripts/env.sh && check_port &&
    exec /usr/bin/python3 -I "${@:3}" "$port"' "update_test.sh $*" "$work" "$(of_layout settings)" \
    "${test[@]}" "$auris" "$work"
fi
