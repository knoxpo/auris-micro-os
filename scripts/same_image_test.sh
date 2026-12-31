#!/bin/bash
# Shows that the same source gives the same image, byte for byte. Takes the last commit, not what is
# changed since. Never touches a board.
#   same_image_test.sh                builds it in two unlike folders, and compares
#   same_image_test.sh record         the same, and stores the hashes in benchmarks/same-image.txt
#   same_image_test.sh check          builds the commit that this file names, and compares with its
#                                     hashes. This is for a second computer
# The images are those of `auris build`: the bootloader, and the examples hello, bench, c-driver-test
# and bluetooth.
set -euo pipefail
cd "$(dirname "$0")/.."
. scripts/env.sh
fail() { echo "FAILED: $*" >&2; exit 1; }
mode=${1:-compare}
file=benchmarks/same-image.txt
case $mode:$# in
  compare:0) commit=HEAD ;;
  record:1)
    [ -z "$(git status --porcelain)" ] || fail "commit first: the hashes have to name their exact source"
    commit=HEAD ;;
  check:1)
    commit=$(sed -n 's/^settings commit: //p' "$file")
    [ -n "$commit" ] || fail "$file names no commit" ;;
  *) echo "usage: same_image_test.sh [record | check]" >&2; exit 2 ;;
esac
full=$(git rev-parse --verify --quiet "$commit^{commit}") ||
  fail "this copy of the repository does not have the commit $commit. Get it with: git fetch origin $commit"
commit=$full
# Only the pinned versions count here, whatever this computer has chosen.
unset AURIS_ESP32_COMPILER AURIS_ESPFLASH RUSTUP_TOOLCHAIN
check_esp || exit 1

work=$(mktemp -d "${TMPDIR:-/tmp}/auris-same-image-XXXXXX")
work=$(cd "$work" && pwd -P)

# The compiler has both its names in a rustup of its own. An older commit asks for `esp`, and there that
# can be another version on this computer.
toolchains=${RUSTUP_HOME:-$HOME/.rustup}/toolchains
compiler=$(cd "$toolchains/$ESP" && pwd -P)
mkdir -p "$work/rustup/toolchains"
for toolchain in "$toolchains/$RUST_VERSION"-*; do ln -s "$toolchain" "$work/rustup/toolchains"; done
for name in esp "auris-esp32-$XTENSA_VERSION-gcc-$XTENSA_GCC_VERSION"; do
  ln -s "$compiler" "$work/rustup/toolchains/$name"
done
export RUSTUP_HOME=$work/rustup AURIS_HOME=$work/auris-home

# Makes a project for each example, builds it, and leaves the images in <folder>/images.
# Usage: build <folder>
build() (
  mkdir -p "$1/auris" "$1/images"
  git archive "$commit" | tar -x -C "$1/auris"
  cd "$1"
  root=$PWD
  # These would change the program on purpose.
  unset RUSTFLAGS CARGO_ENCODED_RUSTFLAGS CARGO_TARGET_DIR
  cargo "+$RUST_VERSION" build --quiet --locked --manifest-path auris/Cargo.toml -p auris-cli --target-dir host
  auris=$root/host/debug/auris
  "$auris" new device --profile micro --target esp32-wroom-32 --os-path "$root/auris" >/dev/null
  cd device
  cp Cargo.toml "$root/plain.toml"
  for name in hello bench c-driver-test bluetooth; do
    example=$root/auris/examples/esp32/$name
    cp "$example"/src/*.rs src
    if [ $name = bench ]; then cp "$root/auris/examples/esp32/bench/boards/bench.toml" boards/device.toml; fi
    cp "$root/plain.toml" Cargo.toml
    add_packages "$root/auris" "$example/Cargo.toml"
    if grep -q '^auris = .*"async"' "$example/Cargo.toml"; then
      sed -i.bak '/^auris = /s/"esp32"/"esp32", "async"/' Cargo.toml
      rm Cargo.toml.bak
    fi
    if [ $name = bluetooth ]; then
      sed -i.bak 's/^\(.*\)-Tauris-kernel.x\(.*\)/&\n\1-Tauris-radio.x\2/' build.rs
    fi
    # The build before has dropped what it did not need. All versions have to come from here.
    cp "$root/auris/Cargo.lock" Cargo.lock
    "$auris" build >"$root/$name.log" 2>&1 || { cat "$root/$name.log"; fail "$name does not build"; }
    cp target/auris/app.bin "$root/images/$name"
    # The same for every program.
    cp target/auris/bootloader.bin "$root/images/bootloader"
  done
)
# Adds what an example of this repository needs to the project, with the versions from here.
# Usage: add_packages <copy of the repository> <Cargo.toml of the example>
add_packages() {
  local name line
  for name in $(sed -n 's/^\([a-z0-9_-]*\)\.workspace = true$/\1/p' "$2" | grep -vxE 'version|edition|rust-version|license|publish' || true); do
    line=$(grep "^$name = " "$1/Cargo.toml")
    echo "${line/path = \"/path = \"$1/}"
  done >lines
  sed -i.bak '/^auris = /r lines' Cargo.toml
  rm lines Cargo.toml.bak
}
hashes() { (cd "$1/images" && shasum -a 256 -- * | sed 's/^/result /'); }

echo "building $commit in $work"
build "$work/a"
hashes "$work/a" | tee "$work/hashes"
if [ "$mode" = check ]; then
  diff <(grep '^result ' "$file") "$work/hashes" ||
    fail "this computer makes other images than the one of $file. They are in $work/a/images"
  echo "the same images as in $file"
else
  # Another place, home for packages, user, language, time zone and number of jobs. All that Cargo
  # has downloaded stays shared.
  other="$work/a much longer path/with/more folders"
  mkdir -p "$other/packages"
  downloads=${CARGO_HOME:-$HOME/.cargo}/registry
  ln -s "$downloads" "$other/packages/registry"
  (
    export CARGO_HOME=$other/packages TZ=Asia/Tokyo LC_ALL=C LANG=C USER=other LOGNAME=other
    export CARGO_BUILD_JOBS=2
    umask 077
    build "$other"
  )
  for image in "$work"/a/images/*; do
    cmp "$image" "$other/images/${image##*/}" || fail "the two folders gave other images. They are in $work"
  done
  echo "both folders gave the same images"
fi
if [ "$mode" = record ]; then
  {
    echo "Hashes of unsigned images, for gate R-01. On a second computer, compare with:"
    echo "scripts/same_image_test.sh check"
    echo "settings commit: $commit"
    echo "settings computer: $(uname -sm)"
    echo "settings compiler: $(rustc "+$ESP" --version)"
    echo "settings $(espflash --version)"
    cat "$work/hashes"
  } >"$file"
  echo "stored in $file"
fi
rm -rf "$work"
