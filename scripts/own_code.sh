#!/bin/bash
# Checks that the bootloader and every ESP32 example hold no Espressif package. Looks at the
# packages in Cargo.lock and of each program, at the names in it, and at the files that the
# linker reads. Never touches a board.
set -euo pipefail
cd "$(dirname "$0")/.."
. scripts/env.sh
target=xtensa-esp32-none-elf
nm=$(ls "$HOME"/.rustup/toolchains/esp/xtensa-esp-elf/*/xtensa-esp-elf/bin/xtensa-esp32-elf-nm | head -1)
# Everything else is refused, so a new package has to be added here on purpose.
packages_ok='auris(-[a-z0-9-]+)?|example-esp32-[a-z-]+|embedded-hal(-async)?|sha2|digest|block-buffer|crypto-common|hybrid-array|typenum|cfg-if'
espressif='esp_(hal|println|backtrace|bootloader|rom|sync|config|metadata|radio|rtos|phy|wifi|alloc|storage)|xtensa_lx|(^|[^_a-z])esp32::|[^0-9]5esp32'
# What only a program that checks signatures may hold: the cryptography of RustCrypto.
signature=auris-signature
signature_packages='base16ct|const-oid|crypto-bigint|der|ecdsa|elliptic-curve|ff|generic-array|group|hmac'
signature_packages+='|p256|primeorder|rand[_-]core|rfc6979|sec1|signature|subtle|version_check|zeroize'
fail() { echo "$1" >&2; exit 1; }
tree() { cargo tree --locked --target $target -e normal,build,no-proc-macro --prefix none "$@" | awk '{ print $1 }' | sort -u; }

# Macros run on this computer, so their packages are only looked at here.
others=$(grep -E '^name = "(esp-|esp32|xtensa-lx)' Cargo.lock || true)
[ -z "$others" ] || fail "Cargo.lock holds: $others"
programs="auris-bootloader-esp32 $(cd examples/esp32 && printf 'example-esp32-%s ' *)"
mkdir -p target/logs
map=$PWD/target/logs/link-$$.map
trap 'rm -f "$map"' EXIT
build=(--locked --release --target $target -Zbuild-std=core,alloc)
cargo +esp build "${build[@]}" --target-dir target/esp32 $(printf ' -p %s' $programs)

for package in $programs; do
  packages=$(tree -p "$package")
  allowed=$packages_ok
  if grep -qx "$signature" <<<"$packages"; then allowed+="|$signature_packages"; fi
  others=$(grep -vxE "$allowed" <<<"$packages" || true)
  [ -z "$others" ] || fail "$package depends on: $others"
  names=$("$nm" -C "target/esp32/$target/release/$package")
  grep -qw _start <<<"$names" || fail "$package has no _start, so this check cannot read it"
  others=$(grep -E "$espressif" <<<"$names" || true)
  [ -z "$others" ] || fail "$package contains: $others"

  # The real build merges all packages into one file before the linker runs. This one keeps
  # them apart, so the link map names each. The map's new name makes Cargo link every time.
  CARGO_PROFILE_RELEASE_LTO=off cargo +esp rustc "${build[@]}" --target-dir target/own-code \
    -p "$package" -- -C "link-arg=-Wl,-Map=$map"
  files=$(awk '$1 == "LOAD" { print $2 }' "$map")
  grep -q '/libauris_chip_esp32-' <<<"$files" || fail "the link map of $package does not name its packages"
  # From .../libauris_boot-0123abcd.rlib to auris-boot. Rust's own object files have other names.
  others=$(sed -E 's#^.*/lib([^/]*)-[0-9a-f]+\.rlib$#\1#; s#^.*/##' <<<"$files" | tr _ - |
    grep -vxE "$allowed|core|alloc|compiler-builtins|$package[-.].*\.o|symbols\.o" || true)
  [ -z "$others" ] || fail "$package is linked with: $others"
  echo "$package: $(wc -l <<<"$packages" | tr -d ' ') packages and $(wc -l <<<"$files" | tr -d ' ') linked files, none from Espressif"
done
