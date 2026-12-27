#!/bin/bash
# Installs the pinned toolchains in your home folder. Needs no Homebrew and no password.
# Safe to run again. Apple silicon Macs only for now.
# Usage: setup.sh, or setup.sh emulator for only the emulator, which is an optional extra.
set -euo pipefail
cd "$(dirname "$0")/.."
. scripts/env.sh

[ "$(uname -sm)" = "Darwin arm64" ] || { echo "setup.sh supports Apple silicon Macs only" >&2; exit 1; }
[ $# -eq 0 ] || [ "$*" = emulator ] || { echo "usage: setup.sh [emulator]" >&2; exit 2; }
xcode-select -p >/dev/null 2>&1 || {
  echo "Apple's command line tools are missing. Run: xcode-select --install" >&2
  exit 1
}

# Goes to a folder of its own. Its libraries come from Homebrew, and this installs none of them.
emulator() {
  local archive=qemu-xtensa-softmmu-esp_develop_${QEMU_VERSION/-/_}-aarch64-apple-darwin.tar.xz
  local program=$QEMU_FOLDER/qemu/bin/qemu-system-xtensa
  mkdir -p "$QEMU_FOLDER"
  [ -f "$QEMU_FOLDER/$archive" ] || curl -fL --progress-bar -o "$QEMU_FOLDER/$archive" \
    "https://github.com/espressif/qemu/releases/download/esp-develop-$QEMU_VERSION/$archive"
  echo "$QEMU_SHA256  $QEMU_FOLDER/$archive" | shasum -a 256 -c - >&2 || {
    echo "delete $QEMU_FOLDER/$archive and try again" >&2
    return 1
  }
  [ -x "$program" ] || tar -xJf "$QEMU_FOLDER/$archive" -C "$QEMU_FOLDER"
  local missing="" library
  for library in $(otool -L "$program" | awk '/^\t\/opt\/homebrew\// { print $1 }'); do
    [ -e "$library" ] || missing="$missing $(cut -d/ -f5 <<<"$library")"
  done
  if [ -n "$missing" ]; then
    echo "The emulator also needs these from Homebrew: brew install$missing" >&2
    return 1
  fi
  "$program" --version | head -1
  echo "Emulator ready. Try: scripts/emulator.sh kernel-test 60 \"kernel tests done\""
}
if [ $# -gt 0 ]; then
  emulator
  exit
fi

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
mkdir -p "$HOME/.cargo/bin"
# Downloads $1 to $tmp/$2 and stops if its SHA-256 is not $3.
fetch() {
  curl -fsSL -o "$tmp/$2" "$1"
  echo "$3  $tmp/$2" | shasum -a 256 -c - >/dev/null || {
    echo "$1 is not the expected file. Nothing from it was installed." >&2
    exit 1
  }
}

if ! command -v rustup >/dev/null; then
  fetch "https://static.rust-lang.org/rustup/archive/$RUSTUP_VERSION/aarch64-apple-darwin/rustup-init" \
    rustup-init "$RUSTUP_SHA256"
  chmod +x "$tmp/rustup-init"
  "$tmp/rustup-init" -y --no-modify-path --profile minimal --default-toolchain none
fi
rustup toolchain install "$RUST_VERSION" --no-self-update --profile minimal \
  --component clippy --component rustfmt --target "$RISCV_TARGET"

# The released espup looks for liblzma in Homebrew. macOS has its own copy in /usr/lib.
espup() { DYLD_FALLBACK_LIBRARY_PATH=/usr/lib command espup "$@"; }
if [ "$(espup --version 2>/dev/null)" != "espup $ESPUP_VERSION" ]; then
  fetch "https://github.com/esp-rs/espup/releases/download/v$ESPUP_VERSION/espup-aarch64-apple-darwin" \
    espup "$ESPUP_SHA256"
  install -m 755 "$tmp/espup" "$HOME/.cargo/bin/espup"
fi
# This exact version, which Homebrew cannot promise.
if [ "$(espflash --version 2>/dev/null)" != "espflash $ESPFLASH_VERSION" ]; then
  fetch "https://github.com/esp-rs/espflash/releases/download/v$ESPFLASH_VERSION/espflash-aarch64-apple-darwin.zip" \
    espflash.zip "$ESPFLASH_SHA256"
  unzip -q "$tmp/espflash.zip" -d "$tmp"
  install -m 755 "$tmp/espflash" "$HOME/.cargo/bin/espflash"
fi

xtensa_ok || espup install --targets esp32 --toolchain-version "$XTENSA_VERSION" \
  --stable-version "$RUST_VERSION" --name esp
xtensa_ok || { echo "the esp toolchain is not version $XTENSA_VERSION" >&2; exit 1; }
echo "Toolchains ready. Next: scripts/check.sh"
