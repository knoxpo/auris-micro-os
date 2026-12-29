#!/bin/bash
# Checks that the bootloader and every ESP32 example hold no Espressif package. Only the radio
# driver may bring one: the closed radio libraries. Looks at the packages in Cargo.lock and of
# each program, at the names in it, and at the files that the linker reads. Never touches a board.
set -euo pipefail
cd "$(dirname "$0")/.."
. scripts/env.sh
target=xtensa-esp32-none-elf
nm=$(ls "$HOME"/.rustup/toolchains/esp/xtensa-esp-elf/*/xtensa-esp-elf/bin/xtensa-esp32-elf-nm | head -1)
# Everything else is refused, so a new package has to be added here on purpose.
packages_ok='auris(-[a-z0-9-]+)?|example-esp32-[a-z-]+|embedded-hal(-async)?|sha2|digest|block-buffer|crypto-common|hybrid-array|typenum|cfg-if'
espressif='esp_(hal|println|backtrace|bootloader|rom|sync|config|metadata|radio|rtos|phy|wifi|alloc|storage)|xtensa_lx|(^|[^_a-z])esp32::|[^0-9]5esp32'
# What only a program that checks signatures or the label code may hold: the cryptography of RustCrypto.
signature='auris-(signature|pairing)'
signature_packages='base16ct|const-oid|crypto-bigint|der|ecdsa|elliptic-curve|ff|generic-array|group|hmac'
signature_packages+='|p256|primeorder|rand[_-]core|rfc6979|sec1|signature|subtle|version_check|zeroize'
# What only a program with the radio driver may hold: the package with the closed libraries, those
# libraries, our linker script for them, and the names of theirs that look like a package.
driver=auris-radio-esp32
radio_package=esp-wifi-sys-esp32
radio_files='lib(btdm-app|phy|rtc|coexist|printf)\.a|auris-radio\.x'
radio_names=' __esp_radio_printf$'
# What only a program with async tasks may hold, so with the feature `async` of the `auris` package:
# Embassy, and small parts.
async=auris-async
async_packages='embassy-(executor|executor-timer-queue|futures|sync|time|time-driver|time-queue-utils)'
async_packages+='|byteorder|cordyceps|critical-section|embedded-io|embedded-io-async|futures-(core|sink)|hash32'
async_packages+='|heapless|nb|stable_deref_trait|void'
# What only a program with Bluetooth may hold, beside those: the host, and for pairing the cryptography.
# In this order: Bluetooth, small parts, cryptography, and what only runs on this computer to make code.
bluetooth=auris-bluetooth
bluetooth_packages='trouble-host|bt-hci|btuuid|uuid'
bluetooth_packages+='|futures|futures-(channel|intrusive|io|task|util)'
bluetooth_packages+='|lock_api|pin-project-lite|portable-atomic|scopeguard|static_cell|zerocopy'
bluetooth_packages+='|aes|base16ct|cipher|cmac|const-oid|crypto-bigint|dbl|der|elliptic-curve|ff|generic-array|group|hkdf'
bluetooth_packages+='|hmac|inout|p256|ppv-lite86|primeorder|rand|rand_chacha|rand_core|sec1|subtle|zeroize'
bluetooth_packages+='|convert_case|darling|darling_core|darling_macro|document-features|embassy-executor-macros|fnv'
bluetooth_packages+='|ident_case|litrs|proc-macro2|quote|strsim|syn|trouble-host-macros|unicode-ident'
bluetooth_packages+='|unicode-segmentation|version_check'
# What only a program that seals messages may hold: AES and what clears its keys.
seal=auris-seal
seal_packages='aes|cipher|generic-array|inout|version_check|zeroize'
fail() { echo "$1" >&2; exit 1; }
tree() { cargo tree --locked --target $target -e normal,build,no-proc-macro --prefix none "$@" | awk '{ print $1 }' | sort -u; }

# Macros run on this computer, so their packages are only looked at here.
others=$(grep -E '^name = "(esp-|esp32|xtensa-lx)' Cargo.lock | grep -vxF "name = \"$radio_package\"" || true)
[ -z "$others" ] || fail "Cargo.lock holds: $others"
others=$(awk -F '"' -v radio="$radio_package" -v driver="$driver" '
  /^name = / { name = $2 }
  /^ "/ { split($2, part, " "); if (part[1] == radio && name != driver) print name }' Cargo.lock)
[ -z "$others" ] || fail "only $driver may use $radio_package, but these do too: $others"
programs="auris-bootloader-esp32 $(cd examples/esp32 && printf 'example-esp32-%s ' *)"
mkdir -p target/logs
map=$PWD/target/logs/link-$$.map
trap 'rm -f "$map"' EXIT
build=(--locked --release --target $target -Zbuild-std=core,alloc)
# Sealing turns on a feature of `aes`. In one build with the programs with Bluetooth, they would get it too.
seals="example-esp32-connect example-esp32-connect-test example-esp32-seal-test"
# These turn on `second-core` of the packages that every program has.
second_core="example-esp32-second-core-test example-esp32-second-core-bench"
cargo +esp build "${build[@]}" --target-dir target/esp32 \
  $(printf '%s\n' $programs | grep -vxF "$(printf '%s\n' $seals $second_core)" | sed 's/^/-p /')
cargo +esp build "${build[@]}" --target-dir target/esp32 $(printf ' -p %s' $seals)
cargo +esp build "${build[@]}" --target-dir target/esp32 $(printf ' -p %s' $second_core)

for package in $programs; do
  packages=$(tree -p "$package")
  allowed=$packages_ok files_ok='' names_ok='' result="none from Espressif"
  if grep -qxE "$signature" <<<"$packages"; then allowed+="|$signature_packages"; fi
  if grep -qxF "$async" <<<"$packages"; then allowed+="|$async_packages"; fi
  if grep -qxF "$bluetooth" <<<"$packages"; then
    allowed+="|$async_packages|$bluetooth_packages"
  fi
  if grep -qxF "$seal" <<<"$packages"; then allowed+="|$seal_packages"; fi
  if grep -qxF "$driver" <<<"$packages"; then
    allowed+="|$radio_package" files_ok="|$radio_files" names_ok=$radio_names
    result="from Espressif only the radio libraries"
  fi
  others=$(grep -vxE "$allowed" <<<"$packages" || true)
  [ -z "$others" ] || fail "$package depends on: $others"
  names=$("$nm" -C "target/esp32/$target/release/$package")
  grep -qw _start <<<"$names" || fail "$package has no _start, so this check cannot read it"
  others=$(grep -E "$espressif" <<<"$names" | grep -vE "${names_ok:-^$}" || true)
  [ -z "$others" ] || fail "$package contains: $others"

  # The real build merges all packages into one file before the linker runs. This one keeps
  # them apart, so the link map names each. The map's new name makes Cargo link every time.
  CARGO_PROFILE_RELEASE_LTO=off cargo +esp rustc "${build[@]}" --target-dir target/own-code \
    -p "$package" -- -C "link-arg=-Wl,-Map=$map"
  files=$(awk '$1 == "LOAD" { print $2 }' "$map")
  grep -q '/libauris_chip_esp32-' <<<"$files" || fail "the link map of $package does not name its packages"
  # From .../libauris_boot-0123abcd.rlib to auris-boot. Rust's own object files have other names.
  # Some packages have _ in their name, and here every name has -.
  others=$(sed -E 's#^.*/lib([^/]*)-[0-9a-f]+\.rlib$#\1#; s#^.*/##' <<<"$files" | tr _ - |
    grep -vxE "$(tr _ - <<<"$allowed")$files_ok|core|alloc|compiler-builtins|$package[-.].*\.o|symbols\.o" || true)
  [ -z "$others" ] || fail "$package is linked with: $others"
  echo "$package: $(wc -l <<<"$packages" | tr -d ' ') packages and $(wc -l <<<"$files" | tr -d ' ') linked files, $result"
done
