#!/bin/bash
# Tests on the host, builds for RISC-V and the ESP32, builds a new project, adds a package from a
# marketplace and runs it in the emulator, if that is installed, compiles the `auris` command
# for other systems, builds from the packed crates, and tests the installers with stand-ins, side by side.
# With names of parts, only those, one after the other: host riscv esp32 lite_1m lite_512k nano signing
# own_code project driver_pages registry hosts crates installers
# Never touches a board.
set -uo pipefail
cd "$(dirname "$0")/.."
. scripts/env.sh
mkdir -p target/logs

host() {
  affected_is_right && cargo fmt --all --check &&
    cargo clippy --locked --all-targets --features auris-kernel/trace --target-dir target/host -- -D warnings &&
    # Goes on after a failure, so that one run shows every problem.
    cargo test --locked --no-fail-fast --features auris-kernel/trace --target-dir target/host &&
    cargo test --locked -p auris-kernel --features near-wraps --target-dir target/host &&
    # Optimised, because only then what was moved away stays in memory, and a test looks for that.
    cargo test --locked --release -p auris-connect --target-dir target/host &&
    # The processor time of each thread, which is off in the runs above, also in the shell.
    cargo clippy --locked -p auris-kernel -p auris-shell --all-targets --features auris-kernel/times,auris-shell/times --target-dir target/host -- -D warnings &&
    cargo test --locked -p auris-kernel -p auris-shell --features auris-kernel/times,auris-shell/times --target-dir target/host &&
    # The update core once more in both layouts of Lite. The first run has that of Micro.
    cargo test --locked -p auris-ota -p auris-ota-link --features auris-chip-esp32/lite-1m --target-dir target/host &&
    cargo test --locked -p auris-ota -p auris-ota-link --features auris-chip-esp32/lite-512k --target-dir target/host &&
    # The `auris` package once more with async tasks, the log and pretended devices, which are off in the runs above.
    cargo clippy --locked -p auris-os --all-targets --features async,log,simulated --target-dir target/host -- -D warnings &&
    cargo test --locked -p auris-os --features async,log,simulated --target-dir target/host &&
    # And with commands of a program, which are off there too.
    cargo clippy --locked -p auris-os --all-targets --features shell --target-dir target/host -- -D warnings &&
    cargo test --locked -p auris-os --features shell --target-dir target/host &&
    # And with light and deep sleep.
    cargo clippy --locked -p auris-os --all-targets --features light-sleep --target-dir target/host -- -D warnings &&
    cargo test --locked -p auris-os --features light-sleep --target-dir target/host &&
    # And with the time of day.
    cargo clippy --locked -p auris-os --all-targets --features clock --target-dir target/host -- -D warnings &&
    cargo test --locked -p auris-os --features clock --target-dir target/host &&
    # And with both, for schedules.
    cargo clippy --locked -p auris-os --all-targets --features light-sleep,schedule --target-dir target/host -- -D warnings &&
    cargo test --locked -p auris-os --features light-sleep,schedule --target-dir target/host &&
    # And with Bluetooth and the messages of Connect.
    cargo clippy --locked -p auris-os --all-targets --features connect --target-dir target/host -- -D warnings &&
    cargo clippy --locked -p auris-os --all-targets --features bluetooth --target-dir target/host -- -D warnings &&
    cargo test --locked -p auris-os --features connect --test bluetooth --test connect --test secured --test secured_breaks --test reconnect --test third_phone --target-dir target/host &&
    cargo test --locked -p auris-os --features bluetooth --test bluetooth --test stored_keys --test stuck_phones --test phone_shares --target-dir target/host &&
    cargo clippy --locked -p auris-os --all-targets --features bluetooth-signal --target-dir target/host -- -D warnings &&
    cargo test --locked -p auris-os --features bluetooth-signal --test lost_phones --target-dir target/host &&
    # Alone, because another package can switch on features of syn that this one forgot to ask for.
    cargo build --locked -p auris-macros --target-dir target/host &&
    /usr/bin/python3 -I scripts/mistakes_test.py target/host &&
    alone fmt --check && alone clippy --locked --all-targets --target-dir target/host -- -D warnings &&
    alone test --locked --target-dir target/host &&
    # The part of the bench without a chip. Its program does not build here.
    rustc --edition 2024 --test -D warnings examples/esp32/bench/src/states.rs -o target/host/bench-states &&
    target/host/bench-states &&
    # And the part of the Bluetooth example without a radio.
    rustc --edition 2024 --test -D warnings examples/esp32/bluetooth/src/record.rs -o target/host/bluetooth-record &&
    target/host/bluetooth-record &&
    release_mode &&
    only_tests_have_the_phone &&
    scripts/mac_phone_test.sh stand-in &&
    /usr/bin/python3 -I scripts/page_examples_test.py &&
    /usr/bin/python3 -I scripts/board_test.py &&
    /usr/bin/python3 -I scripts/flash_file_test.py &&
    /usr/bin/python3 -I scripts/bluetooth_stack_test.py &&
    /usr/bin/python3 -I scripts/test_log_test.py &&
    /usr/bin/python3 -I scripts/stress_test.py &&
    /usr/bin/python3 -I scripts/power_cuts_test.py &&
    /usr/bin/python3 -I scripts/cut_points_test.py &&
    /usr/bin/python3 -I scripts/pull_request_text_test.py
}
# Runs Cargo for the packages for the registry, which are not in the workspace and have their own Cargo.lock.
# Usage: alone <command> <argument>...
alone() {
  local name
  for name in bh1750 veml7700; do
    cargo "$1" --manifest-path "examples/packages/$name/Cargo.toml" "${@:2}" || return
  done
}
# `auris-phone` plays the phone in tests. No other package may use it for more than that, and it does not build for a chip.
only_tests_have_the_phone() {
  local users out
  users=$(cargo tree --locked --workspace --all-features --target all -e normal,build -i auris-phone --depth 1 --prefix none) || return
  # Its own line, and that of the iPhone test app, which nobody uses.
  [ "$(grep -vc '^auris-phone-app ' <<<"$users")" -eq 1 ] || { echo "$users"; echo "auris-phone is only for tests"; return 1; }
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
  grep -F 'auris = { package = "auris-os", git = "https://github.com/knoxpo/auris-micro-os", tag = "v'"$version"'", ' "$work/device/Cargo.toml" ||
    { echo "wrong dependency"; return 1; }
  grep -xF 'auris-device = { git = "https://github.com/knoxpo/auris-micro-os", tag = "v'"$version"'" }' "$work/device/Cargo.toml" ||
    { echo "wrong entry for auris-device"; return 1; }
  if (cd "$work" && "$auris" new other --profile micro --target esp32-wroom-32 --os-path /); then
    echo "a release took --os-path"
    return 1
  fi
}
riscv() {
  # Nothing that is only for tests may reach a program. `simulated` is the feature of the pretended devices.
  if cargo tree --locked -p auris-os --features esp32 -e normal,features --target xtensa-esp32-none-elf |
    grep -E 'auris-mock|feature "simulated"'; then
    echo "a part that is only for tests is in the auris package"
    return 1
  fi
  cargo build --locked --release -p auris-kernel -p auris-async -p auris-bluetooth -p auris-bluetooth-device \
    -p auris-boot -p auris-clock -p auris-connect -p auris-crash -p auris-device -p auris-link -p auris-log -p auris-names -p auris-one-wire \
    -p auris-ota -p auris-ota-link -p auris-pairing -p auris-power -p auris-protocol -p auris-seal -p auris-shell \
    -p auris-signature -p auris-sleep -p auris-storage -p auris-supervisor \
    -p auris-adc-voltage -p auris-ds18b20 -p auris-gpio-button -p auris-gpio-led -p auris-pwm-led -p auris-vl53l0x \
    --target "$RISCV_TARGET" --target-dir target/riscv &&
    alone build --locked --release --target "$RISCV_TARGET" --target-dir target/riscv
}
esp32() {
  local seals="auris-seal auris-protocol auris-connect example-esp32-connect example-esp32-connect-test example-esp32-seal-test"
  # Every crate in the workspace, except the tools for this computer. What seals messages is built alone, because it
  # turns on a feature of `aes`, and Cargo would give that to the other programs with Bluetooth in the same build too.
  # So are the programs for core 1, because they turn on `second-core` of the packages that every program has. The radio
  # beside core 1 is one of them only with a feature.
  build_esp32 --workspace --exclude auris-pack --exclude auris-cli --exclude auris-board --exclude auris-c \
    --exclude auris-schema --exclude auris-phone --exclude auris-phone-app \
    $(printf ' --exclude %s' $seals) --exclude example-esp32-second-core-test --exclude example-esp32-second-core-bench &&
    build_esp32 $(printf ' -p %s' $seals) &&
    build_esp32 -p example-esp32-second-core-test &&
    build_esp32 -p example-esp32-second-core-bench --features starts &&
    build_esp32 -p example-esp32-radio-start --features second-core &&
    # Sleep has to build beside core 1, although a program sleeps only until it starts that core.
    build_esp32 -p example-esp32-second-core-test --features auris-start-esp32/light-sleep,auris-start-esp32/pretended-sleep \
      -p auris-start-esp32 &&
    build_esp32 -p example-esp32-sleep-test \
      --features example-esp32-sleep-test/second-core,example-esp32-sleep-test/pretended-sleep &&
    second_core_mistakes &&
    build_esp32 --manifest-path examples/packages/bh1750/Cargo.toml &&
    build_esp32 --manifest-path examples/packages/veml7700/Cargo.toml &&
    no_paths_in_examples &&
    shell_and_clock_leave_marks &&
    no_cut_points &&
    log_leaves_no_texts &&
    scripts/flash_file.sh target/esp32/xtensa-esp32-none-elf/release/auris-bootloader-esp32 \
      target/esp32/xtensa-esp32-none-elf/release/example-esp32-start-test 0.0.1 target/flash/micro-start-test &&
    short target/flash/micro-start-test/boot.bin &&
    /usr/bin/python3 -I scripts/bluetooth_stack.py \
      target/esp32/xtensa-esp32-none-elf/release/example-esp32-bluetooth \
      target/esp32/xtensa-esp32-none-elf/release/example-esp32-connect &&
    refuses_unoptimised && for_the_emulator &&
    scripts/light_test.sh
}
lite_1m() { small lite-1m; }
lite_512k() { small lite-512k; }
nano() {
  small nano &&
    stops_for_nano ota-test "a program there cannot update itself" &&
    stops_for_nano update-test "a program there cannot update itself" &&
    stops_for_nano trial-test "this layout has one slot, so there is no trial"
}
signing() { releases && signed_start && cut_points; }
own_code() { scripts/own_code.sh; }
# The tests of sleep with the features that their scripts turn on. This only compiles them. Last, because it takes
# the place of the programs without these features.
for_the_emulator() {
  local test features=example-esp32-schedule-test/night packages=()
  for test in sleep-test light-sleep-test clock-test schedule-test; do
    packages+=(-p "example-esp32-$test")
    features+=,example-esp32-$test/pretended-sleep
  done
  build_esp32 "${packages[@]}" --features "$features"
}
# The bootloader with signed start, for every layout, with a key that nobody has. It needs a little
# more than 32 KiB, and only Nano has no room for that.
signed_start() {
  local AURIS_PROFILE limit built=target/esp32/xtensa-esp32-none-elf/release
  build_esp32 -p example-esp32-start-test || return
  for AURIS_PROFILE in micro lite-1m lite-512k nano; do
    export AURIS_PROFILE
    choose_layout || return
    limit=36
    [ "$AURIS_PROFILE" != nano ] || limit=32
    AURIS_START_KEY=$(printf '%064d' 0) build_esp32 -p auris-bootloader-esp32 $layout_args \
      --features auris-bootloader-esp32/signed-start &&
      scripts/flash_file.sh "$built/auris-bootloader-esp32" "$built/example-esp32-start-test" 0.0.1 \
        "target/flash/$AURIS_PROFILE-signed-start" &&
      short "target/flash/$AURIS_PROFILE-signed-start/boot.bin" $limit || return
  done
}
# The bootloader and the tests that run on the board, in a layout of Lite or in Nano. Each has to fit.
# `ota-test`, `update-test` and `trial-test` need a second slot, so for Nano the builds of these have to stop.
small() {
  local AURIS_PROFILE=$1 test tests out built=target/esp32/xtensa-esp32-none-elf/release
  export AURIS_PROFILE
  choose_layout || return
  # `second-core-test` turns a feature on, which is no problem here: each of these is a build of its own.
  tests="kernel-test start-test crash-test board-test flash-test chip-test bus-test uart-test spi-test pulse-test panic-test io-test storage-test signature-test supervisor-test second-core-test shell-test log-test sleep-test light-sleep-test clock-test schedule-test"
  [ "$AURIS_PROFILE" = nano ] || tests+=" ota-test update-test update-power trial-test"
  for test in $tests; do
    build_esp32 -p auris-bootloader-esp32 -p "example-esp32-$test" $layout_args &&
      scripts/flash_file.sh "$built/auris-bootloader-esp32" "$built/example-esp32-$test" 0.0.1 \
        "target/flash/$AURIS_PROFILE-$test" &&
      short "target/flash/$AURIS_PROFILE-$test/boot.bin" || return
  done
  counts_only_for_tests
}
# The code that counts switches and times critical sections is only for `kernel-test`. This needs programs
# that were built one by one, because Cargo gives all programs of one call the same features.
counts_only_for_tests() {
  local built=target/esp32/xtensa-esp32-none-elf/release/example-esp32 code=auris_kernel_esp327measure
  LC_ALL=C grep -qF "$code" "$built-kernel-test" || { echo "kernel-test does not count switches"; return 1; }
  [ -f "$built-supervisor-test" ] && ! LC_ALL=C grep -qF "$code" "$built-supervisor-test" ||
    { echo "supervisor-test has the code that counts switches"; return 1; }
}
# Nano has only 32 KiB for the bootloader. The other layouts have more room, but stay below that too.
# Usage: short <bootloader> [KiB]
short() {
  local size limit=${2:-32}
  size=$(wc -c <"$1") && [ "$size" -le $((limit * 1024)) ] || { echo "$1 has $size bytes, more than $limit KiB"; return 1; }
}
# Usage: stops_for_nano <example> <message>
stops_for_nano() {
  local out AURIS_PROFILE=nano
  export AURIS_PROFILE
  choose_layout || return
  out=$(build_esp32 -p auris-bootloader-esp32 -p "example-esp32-$1" $layout_args 2>&1)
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
    out=$(build_esp32 -p example-esp32-second-core-test --features "mistake-$mistake" 2>&1 </dev/null)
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
# A program with a path of this computer would be another one on the next computer.
no_paths_in_examples() {
  local name found
  for name in $(ls examples/esp32); do
    found=$(LC_ALL=C grep -cF -e "$PWD" -e "$HOME" "target/esp32/xtensa-esp32-none-elf/release/example-esp32-$name")
    [ "$found" = 0 ] || { echo "$name has a path of this computer"; return 1; }
  done
}
# `auris ota sign` refuses a program with a shell by this mark, and by another one a program that takes the time
# from the cable. A program that does neither must not have the marks, even if it is built together with one that
# turns the features on.
shell_and_clock_leave_marks() {
  local built=target/esp32/xtensa-esp32-none-elf/release name mark
  for name in shell:Shell clock:Clock; do
    mark=$'\x01Auris'${name#*:}$'\x01'
    name=${name%:*}
    LC_ALL=C grep -qF "$mark" "$built/example-esp32-$name-test" || { echo "$name-test has no mark"; return 1; }
    if LC_ALL=C grep -lF "$mark" "$built/example-esp32-hello" "$built/example-esp32-update-test"; then
      echo "it has the mark of $name-test, and does not do that"
      return 1
    fi
  done
}
# The code that stops the chip at a point of an update is only for `update_test.sh points` and `pull`. All
# programs here were built together, so one that asked for it would have put it into each of them.
no_cut_points() {
  local name files=(target/esp32/xtensa-esp32-none-elf/release/auris-bootloader-esp32)
  for name in $(ls examples/esp32); do files+=("${files[0]%/*}/example-esp32-$name"); done
  # Not a plain `if grep`: with a file that is missing, grep fails even if another one has the text.
  [ "$(LC_ALL=C grep -LF "cut points: " "${files[@]}")" != "$(printf '%s\n' "${files[@]}")" ] || return 0
  echo "one of these is missing, or can be stopped at the points of an update:"
  LC_ALL=C grep -lF "cut points: " "${files[@]}"
  return 1
}
# With it, both programs build in every layout with two slots, and the check above would find it.
cut_points() {
  local AURIS_PROFILE name built=target/esp32/xtensa-esp32-none-elf/release
  for AURIS_PROFILE in micro lite-1m lite-512k; do
    export AURIS_PROFILE
    choose_layout || return
    build_esp32 -p auris-bootloader-esp32 -p example-esp32-update-test $layout_args \
      --features auris-chip-esp32/cut-points || return
    for name in auris-bootloader-esp32 example-esp32-update-test; do
      LC_ALL=C grep -qF "cut points: " "$built/$name" || { echo "$name with cut-points has no text of it"; return 1; }
    done
  done
}
# The texts of log messages are in the program file, and never in the image for the device.
log_leaves_no_texts() {
  local built=target/esp32/xtensa-esp32-none-elf/release image=target/flash/micro-log-test
  scripts/flash_file.sh "$built/auris-bootloader-esp32" "$built/example-esp32-log-test" 0.0.1 "$image" || return
  LC_ALL=C grep -qF "main {}" "$built/example-esp32-log-test" || { echo "log-test has no texts"; return 1; }
  if LC_ALL=C grep -qF -e "burst {" -e "src/test.rs"$'\t' "$image/app.bin"; then
    echo "the image of log-test has a text of the log"
    return 1
  fi
}
# What a release makes of a shell, in every layout: one that asks for a signature, or none. The byte behind the mark
# is the kind: 1 is open, 2 is signed, and 3 has no key.
releases() {
  local AURIS_PROFILE choice kind key=target/logs/no-key.pub built=target/esp32/xtensa-esp32-none-elf/release
  # Nobody has a key for this one, but the compiler does not know that.
  printf '%065d' 0 >"$key"
  for AURIS_PROFILE in micro lite-1m lite-512k nano; do
    export AURIS_PROFILE
    choose_layout || return
    for choice in "auris/shell-signed" "auris/shell-signed,auris/shell-control" "auris/shell-off"; do
      AURIS_SHELL_KEY=$PWD/$key build_esp32 -p auris-bootloader-esp32 -p example-esp32-shell-test $layout_args \
        --features "example-esp32-shell-test/key,example-esp32-shell-test/adc,$choice" &&
        scripts/flash_file.sh "$built/auris-bootloader-esp32" "$built/example-esp32-shell-test" 0.0.1 \
          "target/flash/$AURIS_PROFILE-release" || return
      for kind in 1 2 3; do
        if [ "$kind" = 2 ] && [ "$choice" != auris/shell-off ]; then
          LC_ALL=C grep -qaF $'\x01AurisShell\x01'"$(printf "\\x$kind")" "target/flash/$AURIS_PROFILE-release/app.bin" ||
            { echo "$choice in $AURIS_PROFILE has no shell that asks for a signature"; return 1; }
        elif LC_ALL=C grep -qaF $'\x01AurisShell\x01'"$(printf "\\x$kind")" "target/flash/$AURIS_PROFILE-release/app.bin"; then
          echo "$choice in $AURIS_PROFILE has a shell of kind $kind"
          return 1
        fi
      done
    done
  done
}
# Without optimisation, flash access would hang the chip, so such a build has to stop.
refuses_unoptimised() {
  local out
  out=$(cargo_esp build --locked -p auris-chip-esp32 --target xtensa-esp32-none-elf \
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
    RUSTFLAGS=-Dwarnings cargo_esp check --locked -p auris-cli --tests -Zbuild-std \
      --target "$triple" --target-dir target/hosts || return
  done
}

# Programs that have nothing but the crates as they go to crates.io.
crates() {
  /usr/bin/python3 -I scripts/release.py test-crates &&
    /usr/bin/python3 -I scripts/release.py test-crates "$ESP"
}

installers() {
  scripts/install_test.sh && /usr/bin/python3 -I scripts/release_test.py &&
    /usr/bin/python3 -I scripts/release_steps_test.py
}

project() { scripts/project_test.sh; }
driver_pages() {
  cargo build --locked -p auris-cli -p auris-pack --target-dir target/project-tools && python3 scripts/driver_pages_test.py
}
registry() { scripts/registry_test.sh; }

# Runs parts one after the other. Says how long each one took as soon as it ends.
run() {
  local part start failed=0
  for part in "$@"; do
    start=$SECONDS
    if ("$part") 2>&1 | keep "target/logs/$part.log"; then
      echo "ok    $part, $((SECONDS - start)) s"
      grep "^SKIPPED" "target/logs/$part.log"
    else
      echo "FAIL  $part, $((SECONDS - start)) s"; tail -40 "target/logs/$part.log"; failed=1
    fi
  done
  return $failed
}
# On GitHub each part has a job of its own, so there the output also shows right away.
keep() { if [ -n "${GITHUB_ACTIONS:-}" ]; then tee "$1"; else cat >"$1"; fi; }

# Each line runs beside the others. The parts of one line take turns, because they use the same folder for builds.
all="host
riscv
esp32 lite_1m lite_512k nano signing own_code
project driver_pages
registry
hosts
crates
installers"
# Reads names of changed files and prints the parts that these can affect, one per line. GitHub makes a job of
# each one, so a new part runs there too. Only what is named here leaves parts out. Who reads a page or the change
# log in another part has to add that part here.
affected() {
  local file part chosen=
  while read -r file; do
    case $file in
      apps/docs/content/*) chosen+=" host project driver_pages " ;;
      apps/docs/*) chosen+=" none " ;;
      CHANGELOG.md) chosen+=" installers " ;;
      *) chosen=; break ;;
    esac
  done
  for part in $all; do
    case "${chosen:- $part }" in *" $part "*) echo "$part" ;; esac
  done
}
affected_is_right() {
  [ "$(affected <<<apps/docs/src/app.tsx)" = "" ] &&
    [ "$(printf '%s\n' CHANGELOG.md apps/docs/content/docs/a.md | affected | paste -sd ' ' -)" = "host project driver_pages installers" ] &&
    [ "$(printf '%s\n' CHANGELOG.md docs/a.md apps/docs/b | affected)" = "$(printf '%s\n' $all)" ] &&
    [ "$(affected </dev/null)" = "$(printf '%s\n' $all)" ] || { echo "wrong parts for a change"; return 1; }
}
if [ "${1:-}" = --affected ]; then affected; exit; fi
for part in "$@"; do
  case " ${all//$'\n'/ } " in *" $part "*) ;; *) echo "there is no part $part. They are: ${all//$'\n'/ }"; exit 2 ;; esac
done
# `auris::board` looks up all packages without the network, also those that no part builds.
cargo fetch --locked --quiet || exit 1
lines=$all
[ $# -eq 0 ] || lines=$*
pids=()
while read -ra parts; do
  run "${parts[@]}" </dev/null &
  pids+=($!)
done <<<"$lines"
status=0
for pid in "${pids[@]}"; do wait "$pid" || status=1; done
exit $status
