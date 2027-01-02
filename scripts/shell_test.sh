#!/bin/bash
# Runs examples/esp32/shell-test, sends commands to its shell with the real `auris` command, in frames, and
# as somebody types them, and measures what the shell costs. Then the same with examples/esp32/apps, which
# has two apps with a command of the same name. Then with releases of shell-test: one whose shell runs only
# what is signed, beside a thread that reads the ADC all the time, and one without a shell. Then the shell
# beside a log, in a development build and in a release. At last, `auris time set` with a release. Usage:
#   shell_test.sh emulator      in Espressif's emulator. Needs no board
#   shell_test.sh board         on the board. PORT chooses it if there are several. It needs nobody, and ends
#                               by itself after at most 30 minutes, once the program is built and no other
#                               script has the board. The last line says if all passed
#   shell_test.sh emulator time, shell_test.sh board time
#                               only the last part, which takes about 2 minutes on the board
#   shell_test.sh emulator tasks, shell_test.sh board tasks
#                               only the part about the processor time of the threads, `auris inspect tasks`
#   shell_test.sh emulator power, shell_test.sh board power
#                               only the part about the battery, `auris inspect power`. It needs no battery
#   shell_test.sh emulator settings, shell_test.sh board settings
#                               only the part about the settings. On the board, it writes to the place of the
#                               settings, and removes its own at the end. It leaves pairing keys alone
#   shell_test.sh emulator files, shell_test.sh board files
#                               only the part about files. On the board, it writes to the first 64 KiB of the
#                               volumes, where the files of other tests are lost
#   shell_test.sh emulator tree, shell_test.sh board tree
#                               only the part about the tree of names. It uses the volumes as the part about files
#   shell_test.sh size          only builds, and compares with the same program without a shell
# AURIS_PROFILE chooses the profile, as in run.sh.
# On the board, it writes the bootloader, the program and an empty slot choice, as run.sh does, once for each
# program. The last one stays there. The keys are made for this run, and stay in the folder for builds.
set -euo pipefail
cd "$(dirname "$0")/.."
. scripts/env.sh
[[ "$*" =~ ^(emulator|board|size|(emulator|board) (time|tasks|power|settings|files|tree))$ ]] ||
  { echo "usage: shell_test.sh size, or shell_test.sh emulator|board [time|tasks|power|settings|files|tree]" >&2; exit 2; }
choose_layout
if [ "$1" = board ]; then
  find_port
  export port
fi
built=target/esp32/xtensa-esp32-none-elf/release
work=$PWD/target/shell-test/$layout
rm -rf "$work"
mkdir -p "$work"
size=$ESP_GCC/xtensa-esp32-elf-size
# Usage: make <name> [option for Cargo]
make() {
  build_esp32 -p auris-bootloader-esp32 -p example-esp32-shell-test $layout_args "${@:2}"
  cp "$built/example-esp32-shell-test" "$work/$1.elf"
  scripts/flash_file.sh "$built/auris-bootloader-esp32" "$work/$1.elf" 0.0.1 "$work/$1"
}
make without --no-default-features
make with
cargo build --quiet --locked --target-dir target/host -p auris-cli
auris=$PWD/target/host/debug/auris
# `auris shell` finds the first one by its name. The others must not open anything: another one with the same ID,
# and that of the updates.
export AURIS_HOME=$work/home
(cd "$work" && "$auris" ota key shell-test-shell --id 2 && "$auris" ota key foreign --id 2 &&
  "$auris" ota key shell-test) >"$work/keys.log"
export AURIS_SHELL_KEY=$work/shell-test-shell.pub
# What `auris build --release` passes on, for each choice in auris.toml.
key=example-esp32-shell-test/key
make signed --features "$key,auris/shell-signed"
make control --features "$key,auris/shell-signed,auris/shell-control"
make off --features auris/shell-off
make without-key --features auris/shell-signed
make clock --features "$key,auris/shell-signed,auris/clock"
make clock-off --features auris/shell-off,auris/clock
make times --features auris/task-times
make settings --features example-esp32-shell-test/settings
make files --features example-esp32-shell-test/files
make tree-alone --features example-esp32-shell-test/tree
make tree --features example-esp32-shell-test/files,example-esp32-shell-test/tree
make tree-signed --features "$key,example-esp32-shell-test/tree,auris/shell-signed"
make tree-off --features example-esp32-shell-test/tree,auris/shell-off
if LC_ALL=C grep -qaF "Says what has this name" "$work/tree-off/app.bin"; then
  echo "FAILED: a release without a shell has the commands for the tree" >&2
  exit 1
fi
# Only Micro has room for volumes in flash.
volumes=scratch
[ "$(of_layout size)" = "$(of_layout visible)" ] || volumes="data scratch"
echo "$volumes" >"$work/volumes"
# Nano has no updates, so there only the shell uses the settings.
[ "$layout" = nano ] || make settings-updates --features example-esp32-shell-test/settings,example-esp32-shell-test/updates
make times-signed --features "$key,auris/task-times,auris/shell-signed"
build_esp32 -p auris-bootloader-esp32 -p example-esp32-power $layout_args --features example-esp32-power/shell
scripts/flash_file.sh "$built/auris-bootloader-esp32" "$built/example-esp32-power" 0.0.1 "$work/power"
# Only a signed shell in a program with a clock has the command.
for name in with signed control clock clock-off; do
  has=0
  if LC_ALL=C grep -qaF "Sets the time of day" "$work/$name/app.bin"; then has=1; fi
  [ $has = "$([ $name = clock ] && echo 1 || echo 0)" ] || { echo "FAILED: the command time in $name" >&2; exit 1; }
done
# The mark in the program decides, whichever command built it.
signs() { # <name> <text>
  local out
  out=$("$auris" ota sign --product shell-test --file "$work/$1/all.img" --epoch 0 --out "$work/$1.ota" \
    --key "$AURIS_HOME/keys/shell-test.key" 2>&1) || true
  grep -qF "$2" <<<"$out" || { echo "$out"; echo "FAILED: auris ota sign with the program $1" >&2; exit 1; }
}
if [ "$layout" = nano ]; then
  # It has no updates, so there is nothing to sign.
  for name in with without-key signed control off clock; do signs "$name" "room for one program only"; done
else
  signs with "a shell that is open to whoever has the cable"
  signs without-key "nobody could use the shell of this release"
  signs signed "shell    only for the owner of a key"
  signs control "shell    only for the owner of a key"
  signs clock "shell    only for the owner of a key"
  signs off "Signed shell-test 0.0.1"
  [ ! -e "$work/with.ota" ] && [ ! -e "$work/without-key.ota" ] || { echo "FAILED: a release was written" >&2; exit 1; }
  echo "pass  auris ota sign refuses an open shell and one without a key, and takes a signed one and none"
fi
# What a program takes: the file in flash, and the parts of memory.
for name in without with signed control off clock tree-alone files tree; do
  "$size" -A "$work/$name.elf" | awk -v name="$name" -v file="$(wc -c <"$work/$name/app.bin")" '
    $1 ~ /^\.iram/ || $1 == ".vectors" { code += $2 }
    $1 == ".data" || $1 == ".bss" { data += $2 }
    END { printf "%s: %d bytes of flash, %d of instruction memory, %d of data memory\n", name, file, code, data }'
done | tee "$work/size.txt"
awk '{ flash[NR] = $2; code[NR] = $6; data[NR] = $10 } END {
  printf "the shell: %d bytes of flash, %d of instruction memory, %d of data memory, with its stack and a second one of 6144\n",
    flash[2] - flash[1], code[2] - code[1], data[2] - data[1]
  printf "signing in: %d bytes of flash more, %d of instruction memory, %d of data memory, most of it for two stacks\n",
    flash[3] - flash[2], code[3] - code[2], data[3] - data[2]
  printf "a release without a shell: %d bytes of flash more than the program that never had one\n", flash[5] - flash[1]
  printf "the clock beside a signed shell: %d bytes of flash more, %d of instruction memory, %d of data memory\n",
    flash[6] - flash[3], code[6] - code[3], data[6] - data[3]
  printf "the tree of names: %d bytes of flash, %d of instruction memory, %d of data memory\n",
    flash[7] - flash[2], code[7] - code[2], data[7] - data[2]
  printf "the tree with volumes: %d bytes of flash more than the commands for files, %d of instruction memory, %d of data memory\n",
    flash[9] - flash[8], code[9] - code[8], data[9] - data[8]
  if (flash[7] - flash[2] > 5120 || flash[9] - flash[8] > 5120 || data[7] > data[2] || data[9] > data[8]) {
    print "FAILED: the tree of names takes more than 5 KiB of flash, or data memory"
    exit 1
  } }' "$work/size.txt"
# With what is not part of the size: a crash, commands, two apps, and voltages.
programs() {
  make test --features example-esp32-shell-test/crash-once,example-esp32-shell-test/commands
  build_esp32 -p auris-bootloader-esp32 -p example-esp32-apps $layout_args
  scripts/flash_file.sh "$built/auris-bootloader-esp32" "$built/example-esp32-apps" 0.0.1 "$work/apps"
  own=$key,example-esp32-shell-test/commands,example-esp32-shell-test/adc
  make release --features "$own,auris/shell-signed,auris/shell-control"
  # With a signature that this key made for an update, and not for the shell.
  [ "$layout" = nano ] || "$auris" ota sign --product shell-test --file "$work/release/all.img" --epoch 0 --out "$work/release.ota" \
    --key "$AURIS_HOME/keys/shell-test-shell.key"
  mkdir "$work/texts"
  make log --features example-esp32-shell-test/log
  make log-release --features "$key,example-esp32-shell-test/log,auris/shell-signed"
  for name in log log-release; do
    pack log "$work/$name.elf" "$work/$name/app.bin" "$work/texts"
    LC_ALL=C grep -qaF "beside the shell for {}" "$work/$name.elf" || { echo "FAILED: $name has no log texts" >&2; exit 1; }
    if LC_ALL=C grep -qaF "beside the shell" "$work/$name/all.img"; then
      echo "FAILED: the image of $name has a text of the log" >&2
      exit 1
    fi
  done
}
[ -z "${2:-}" ] || programs() { :; }
case $1 in
  emulator)
    # Slot A as an update that has not confirmed itself yet. Nano has no trials.
    on_trial=
    if choice=$(of_layout slot_choice) && [ -n "$choice" ]; then
      on_trial=$work/on-trial.img
      /usr/bin/python3 -I scripts/on_trial.py "$work/with/all.img" "$choice" "$on_trial"
    fi
    programs
    /usr/bin/python3 -I scripts/shell_test.py "${2:-all}" "$auris" "$work" \
      "$QEMU_FOLDER/qemu/bin/qemu-system-xtensa" "$(of_layout size)" "$on_trial"
    ;;
  board)
    programs
    # Nobody else gets the board in between.
    AURIS_AGENT=${AURIS_AGENT:-shell_test.sh} scripts/board.sh /usr/bin/python3 -I scripts/shell_test.py \
      "${2:-all}" "$auris" "$work" "$port"
    ;;
esac
