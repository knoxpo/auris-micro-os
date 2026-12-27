#!/bin/bash
# Installs the pinned toolchains in your home folder, for work on Auris itself. Needs no Homebrew
# and no password. Safe to run again. Apple silicon Macs only for now.
# Usage: setup.sh, or setup.sh emulator for only the emulator, which is an optional extra.
set -euo pipefail
cd "$(dirname "$0")/.."
. scripts/env.sh

[ "$(uname -sm)" = "Darwin arm64" ] || { echo "setup.sh supports Apple silicon Macs only" >&2; exit 1; }
[ $# -eq 0 ] || [ "$*" = emulator ] || { echo "usage: setup.sh [emulator]" >&2; exit 2; }

# Goes to a folder of its own. Its libraries come from Homebrew, and this installs none of them.
emulator() {
  local archive=qemu-xtensa-softmmu-esp_develop_${QEMU_VERSION/-/_}-aarch64-apple-darwin.tar.xz
  local program=$QEMU_FOLDER/qemu/bin/qemu-system-xtensa
  mkdir -p "$QEMU_FOLDER"
  [ -f "$QEMU_FOLDER/$archive" ] || curl -fL --progress-bar -o "$QEMU_FOLDER/$archive" \
    "https://github.com/espressif/qemu/releases/download/esp-develop-$QEMU_VERSION/$archive"
  echo "$QEMU_SHA256_aarch64_apple_darwin  $QEMU_FOLDER/$archive" | shasum -a 256 -c - >&2 || {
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

xcode-select -p >/dev/null 2>&1 || {
  echo "Apple's command line tools are missing. Run: xcode-select --install" >&2
  exit 1
}
if ! command -v rustup >/dev/null; then
  tmp=$(mktemp -d)
  trap 'rm -rf "$tmp"' EXIT
  address=https://static.rust-lang.org/rustup/archive/$RUSTUP_VERSION/aarch64-apple-darwin/rustup-init
  curl -fsSL --proto =https -o "$tmp/rustup-init" "$address"
  echo "$RUSTUP_SHA256_aarch64_apple_darwin  $tmp/rustup-init" | shasum -a 256 -c - >/dev/null || {
    echo "$address is not the expected file. Nothing was installed." >&2
    exit 1
  }
  chmod +x "$tmp/rustup-init"
  "$tmp/rustup-init" -y --no-modify-path --profile minimal --default-toolchain none
fi
rustup toolchain install "$RUST_VERSION" --no-self-update --profile minimal \
  --component clippy --component rustfmt --target "$RISCV_TARGET"

# Everything for the ESP32 comes from the command that this repository builds.
cargo run --locked -p auris-cli --target-dir target/host -- setup --yes
echo "Toolchains ready. Next: scripts/check.sh"
