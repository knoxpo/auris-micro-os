#!/bin/bash
# Installs the pinned toolchains in your home folder. Needs no Homebrew and no password.
# Safe to run again. Apple silicon Macs only for now.
set -euo pipefail
cd "$(dirname "$0")/.."
. scripts/env.sh

[ "$(uname -sm)" = "Darwin arm64" ] || { echo "setup.sh supports Apple silicon Macs only" >&2; exit 1; }
xcode-select -p >/dev/null 2>&1 || {
  echo "Apple's command line tools are missing. Run: xcode-select --install" >&2
  exit 1
}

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
