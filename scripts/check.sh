#!/bin/bash
# Tests on the host, builds for RISC-V and the ESP32, builds a new project, compiles the `auris`
# command for other systems, and tests the installers with stand-ins, side by side.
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
    # Optimised, because only then what was moved away stays in memory, and a test looks for that.
    cargo test --locked --release -p auris-connect --target-dir target/host &&
    # The update core once more in both layouts of Lite. The first run has that of Micro.
    cargo test --locked -p auris-ota -p auris-ota-link --features auris-chip-esp32/lite-1m --target-dir target/host &&
    cargo test --locked -p auris-ota -p auris-ota-link --features auris-chip-esp32/lite-512k --target-dir target/host &&
    # The `auris` package once more with async tasks, with Bluetooth, and with the messages of Connect. All
    # are off in the runs above.
    cargo clippy --locked -p auris --all-targets --features async --target-dir target/host -- -D warnings &&
    cargo test --locked -p auris --features async --target-dir target/host &&
    cargo clippy --locked -p auris --all-targets --features connect --target-dir target/host -- -D warnings &&
    cargo clippy --locked -p auris --all-targets --features bluetooth --target-dir target/host -- -D warnings &&
    cargo test --locked -p auris --features connect --test bluetooth --test connect --test secured --test secured_breaks --test reconnect --test third_phone --target-dir target/host &&
    cargo test --locked -p auris --features bluetooth --test bluetooth --test stored_keys --test stuck_phones --test phone_shares --target-dir target/host &&
    cargo clippy --locked -p auris --all-targets --features bluetooth-signal --target-dir target/host -- -D warnings &&
    cargo test --locked -p auris --features bluetooth-signal --test lost_phones --target-dir target/host &&
    # Alone, because another package can switch on features of syn that this one forgot to ask for.
    cargo build --locked -p auris-macros --target-dir target/host &&
    /usr/bin/python3 -I scripts/mistakes_test.py target/host &&
    # The part of the bench without a chip. Its program does not build here.
    rustc --edition 2024 --test -D warnings examples/esp32/bench/src/states.rs -o target/host/bench-states &&
    target/host/bench-states &&
    # And the part of the Bluetooth example without a radio.
    rustc --edition 2024 --test -D warnings examples/esp32/bluetooth/src/record.rs -o target/host/bluetooth-record &&
    target/host/bluetooth-record &&
    release_mode &&
    only_tests_have_the_phone &&
    scripts/mac_phone_test.sh stand-in &&
    /usr/bin/python3 -I scripts/board_test.py &&
    /usr/bin/python3 -I scripts/bluetooth_stack_test.py &&
    /usr/bin/python3 -I scripts/test_log_test.py &&
    /usr/bin/python3 -I scripts/stress_test.py &&
    /usr/bin/python3 -I scripts/power_cuts_test.py
}
# `auris-phone` plays the phone in tests. No other package may use it for more than that, and it does not build for a chip.
only_tests_have_the_phone() {
  local users out
  users=$(cargo tree --locked --workspace --all-features --target all -e normal,build -i auris-phone --depth 1 --prefix none) || return
  # Its own line is the only one.
  [ "$(wc -l <<<"$users")" -eq 1 ] || { echo "$users"; echo "auris-phone is only for tests"; return 1; }
  users=$(cargo tree --locked --workspace --all-features --target all -e normal,build -i spake2plus --depth 1 --prefix none | tail -n +2) || return
  [[ "$users" == "auris-phone "* ]] && [ "$(wc -l <<<"$users")" -eq 1 ] ||
    { echo "$users"; echo "spake2plus is only for tests"; return 1; }
  out=$(cargo check --locked -p auris-phone --lib --target "$RISCV_TARGET" --target-dir target/riscv 2>&1)
  if [ $? -eq 0 ] || ! grep -qF "No program for a device may have it" <<<"$out"; then
    echo "$out"
    echo "a build of auris-phone for a chip did not stop with its message"
    return 1
  fi
}
# The `auris` command as a release: it names its version of Auris, and nothing of this computer.
release_mode() {
  local work=target/release-mode auris=$PWD/target/release-mode/debug/auris version
  version=$(sed -n '/^\[workspace\.package\]/,/^\[/s/^version = "\(.*\)"$/\1/p' Cargo.toml)
  AURIS_RELEASE=$version CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_DEV_STRIP=symbols \
    RUSTFLAGS="--remap-path-prefix=$PWD=auris --remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=cargo --remap-path-prefix=$(rustc --print sysroot)=rust" \
    cargo build --locked -p auris-cli --target-dir "$work" || return
  [ "$("$auris" --version)" = "auris $version" ] || { echo "wrong version"; return 1; }
  if LC_ALL=C grep -aoF -m1 -e "$PWD" -e "$HOME" "$auris"; then echo "it has a path of this computer"; return 1; fi
  rm -rf "$work/device"
  (cd "$work" && "$auris" new device --profile micro --target esp32-wroom-32) || return
  grep -F 'auris = { git = "https://github.com/knoxpo/auris-micro-os", tag = "v'"$version"'", ' "$work/device/Cargo.toml" ||
    { echo "wrong dependency"; return 1; }
  if (cd "$work" && "$auris" new other --profile micro --target esp32-wroom-32 --os-path /); then
    echo "a release took --os-path"
    return 1
  fi
}
riscv() {
  cargo build --locked --release -p auris-kernel -p auris-async -p auris-bluetooth -p auris-bluetooth-device \
    -p auris-boot -p auris-connect -p auris-crash -p auris-ota -p auris-ota-link -p auris-pairing -p auris-protocol -p auris-signature -p auris-storage \
    -p auris-seal -p auris-supervisor \
    -p auris-adc-voltage -p auris-gpio-button -p auris-gpio-led -p auris-mock-indicator -p auris-vl53l0x \
    --target "$RISCV_TARGET" --target-dir target/riscv
}
esp32() {
  local seals="auris-seal auris-protocol auris-connect example-esp32-connect example-esp32-connect-test example-esp32-seal-test"
  # Every crate in the workspace, except the tools for this computer. What seals messages is built alone, because it
  # turns on a feature of `aes`, and Cargo would give that to the other programs with Bluetooth in the same build too.
  # So are the programs for core 1, because they turn on `second-core` of the packages that every program has. The radio
  # beside core 1 is one of them only with a feature.
  cargo +esp build --locked --release --workspace --exclude auris-pack --exclude auris-cli --exclude auris-board --exclude auris-schema --exclude auris-phone \
    $(printf ' --exclude %s' $seals) --exclude example-esp32-second-core-test --exclude example-esp32-second-core-bench \
    --target xtensa-esp32-none-elf -Zbuild-std=core,alloc --target-dir target/esp32 &&
    cargo +esp build --locked --release $(printf ' -p %s' $seals) \
      --target xtensa-esp32-none-elf -Zbuild-std=core,alloc --target-dir target/esp32 &&
    cargo +esp build --locked --release -p example-esp32-second-core-test \
      --target xtensa-esp32-none-elf -Zbuild-std=core,alloc --target-dir target/esp32 &&
    cargo +esp build --locked --release -p example-esp32-second-core-bench --features starts \
      --target xtensa-esp32-none-elf -Zbuild-std=core,alloc --target-dir target/esp32 &&
    cargo +esp build --locked --release -p example-esp32-radio-start --features second-core \
      --target xtensa-esp32-none-elf -Zbuild-std=core,alloc --target-dir target/esp32 &&
    second_core_mistakes &&
    scripts/flash_file.sh target/esp32/xtensa-esp32-none-elf/release/auris-bootloader-esp32 \
      target/esp32/xtensa-esp32-none-elf/release/example-esp32-start-test 0.0.1 target/flash/micro-start-test &&
    short target/flash/micro-start-test/boot.bin &&
    /usr/bin/python3 -I scripts/bluetooth_stack.py \
      target/esp32/xtensa-esp32-none-elf/release/example-esp32-bluetooth \
      target/esp32/xtensa-esp32-none-elf/release/example-esp32-connect &&
    small &&
    refuses_unoptimised &&
    scripts/own_code.sh && signed_start
}
# The bootloader with signed start, for every layout, with a key that nobody has. It needs a little
# more than 32 KiB, and only Nano has no room for that.
signed_start() {
  local AURIS_PROFILE limit built=target/esp32/xtensa-esp32-none-elf/release
  for AURIS_PROFILE in micro lite-1m lite-512k nano; do
    export AURIS_PROFILE
    choose_layout || return
    limit=36
    [ "$AURIS_PROFILE" != nano ] || limit=32
    AURIS_START_KEY=$(printf '%064d' 0) cargo +esp build --locked --release --target xtensa-esp32-none-elf \
      -Zbuild-std=core,alloc --target-dir target/esp32 -p auris-bootloader-esp32 $layout_args \
      --features auris-bootloader-esp32/signed-start &&
      scripts/flash_file.sh "$built/auris-bootloader-esp32" "$built/example-esp32-start-test" 0.0.1 \
        "target/flash/$AURIS_PROFILE-signed-start" &&
      short "target/flash/$AURIS_PROFILE-signed-start/boot.bin" $limit || return
  done
}
# The bootloader and the tests that run on the board, in both layouts of Lite and in
# Nano. Each has to fit. `ota-test`, `update-test` and `trial-test` need a second slot, so for Nano
# the builds of these have to stop.
small() {
  local AURIS_PROFILE test tests out built=target/esp32/xtensa-esp32-none-elf/release
  for AURIS_PROFILE in lite-1m lite-512k nano; do
    export AURIS_PROFILE
    choose_layout || return
    # `second-core-test` turns a feature on, which is no problem here: each of these is a build of its own.
    tests="kernel-test start-test crash-test board-test flash-test chip-test bus-test storage-test signature-test supervisor-test second-core-test"
    [ "$AURIS_PROFILE" = nano ] || tests+=" ota-test update-test trial-test"
    for test in $tests; do
      cargo +esp build --locked --release --target xtensa-esp32-none-elf -Zbuild-std=core,alloc \
        --target-dir target/esp32 -p auris-bootloader-esp32 -p "example-esp32-$test" $layout_args &&
        scripts/flash_file.sh "$built/auris-bootloader-esp32" "$built/example-esp32-$test" 0.0.1 \
          "target/flash/$AURIS_PROFILE-$test" &&
        short "target/flash/$AURIS_PROFILE-$test/boot.bin" || return
    done
  done
  stops_for_nano ota-test "a program there cannot update itself" &&
    stops_for_nano update-test "a program there cannot update itself" &&
    stops_for_nano trial-test "this layout has one slot, so there is no trial"
}
# Nano has only 32 KiB for the bootloader. The other layouts have more room, but stay below that too.
# Usage: short <bootloader> [KiB]
short() {
  local size limit=${2:-32}
  size=$(wc -c <"$1") && [ "$size" -le $((limit * 1024)) ] || { echo "$1 has $size bytes, more than $limit KiB"; return 1; }
}
# Usage: stops_for_nano <example> <message>
stops_for_nano() {
  local out
  out=$(cargo +esp build --locked --release --target xtensa-esp32-none-elf -Zbuild-std=core,alloc \
    --target-dir target/esp32 -p auris-bootloader-esp32 -p "example-esp32-$1" $layout_args 2>&1)
  if [ $? -eq 0 ] || ! grep -qF "$2" <<<"$out"; then
    echo "$out"
    echo "a build of $1 for Nano did not stop with its message"
    return 1
  fi
}
# What core 1 must not do does not compile. Each of these is a feature of its test program.
second_core_mistakes() {
  local mistake message out
  while IFS='|' read -r mistake message; do
    out=$(cargo +esp build --locked --release -p example-esp32-second-core-test --features "mistake-$mistake" \
      --target xtensa-esp32-none-elf -Zbuild-std=core,alloc --target-dir target/esp32 2>&1 </dev/null)
    if [ $? -eq 0 ] || ! grep -qF -- "$message" <<<"$out"; then
      echo "$out"
      echo "mistake-$mistake on core 1 did not stop the build with its message"
      return 1
    fi
  done <<'END'
thread|expected fn pointer `fn(SecondCoreCx) -> _`
lock|expected `&ThreadCx`, found `&SecondCoreCx`
context|`cx` captured here
end|expected fn pointer `fn(SecondCoreCx) -> !`
stack|expected `&SecondCoreStack<_>`, found `&Stack<4096>`
cell|`Cell<u32>` cannot be shared between threads safely
END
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

# The `auris` command for Windows and Linux. This only compiles it: nobody has run it there yet.
hosts() {
  local triple
  for triple in x86_64-pc-windows-msvc x86_64-unknown-linux-musl; do
    RUSTFLAGS=-Dwarnings cargo +esp check --locked -p auris-cli --tests -Zbuild-std \
      --target "$triple" --target-dir target/hosts || return
  done
}

installers() {
  scripts/install_test.sh && /usr/bin/python3 -I scripts/release_test.py &&
    /usr/bin/python3 -I scripts/release_steps_test.py
}

host >target/logs/host.log 2>&1 & host_pid=$!
riscv >target/logs/riscv.log 2>&1 & riscv_pid=$!
esp32 >target/logs/esp32.log 2>&1 & esp32_pid=$!
scripts/project_test.sh >target/logs/project.log 2>&1 & project_pid=$!
hosts >target/logs/hosts.log 2>&1 & hosts_pid=$!
installers >target/logs/installers.log 2>&1 & installers_pid=$!

status=0
report() {
  if wait "$2"; then echo "ok    $1"; else echo "FAIL  $1"; tail -40 "target/logs/$1.log"; status=1; fi
}
report host "$host_pid"
report riscv "$riscv_pid"
report esp32 "$esp32_pid"
report project "$project_pid"
report hosts "$hosts_pid"
report installers "$installers_pid"
exit $status
