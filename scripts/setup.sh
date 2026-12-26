#!/bin/bash
# Installs the pinned toolchains. Safe to run again. Apple silicon Macs only for now.
set -euo pipefail
cd "$(dirname "$0")/.."
. scripts/env.sh

[ "$(uname -sm)" = "Darwin arm64" ] || { echo "setup.sh supports Apple silicon Macs only" >&2; exit 1; }
command -v rustup >/dev/null || brew install rustup

rustup toolchain install "$RUST_VERSION" --profile minimal \
  --component clippy --component rustfmt --target "$RISCV_TARGET"

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
mkdir -p "$HOME/.cargo/bin"
if [ "$(espup --version 2>/dev/null)" != "espup $ESPUP_VERSION" ]; then
  curl -fsSL -o "$tmp/espup" \
    "https://github.com/esp-rs/espup/releases/download/v$ESPUP_VERSION/espup-aarch64-apple-darwin"
  echo "$ESPUP_SHA256  $tmp/espup" | shasum -a 256 -c -
  install -m 755 "$tmp/espup" "$HOME/.cargo/bin/espup"
fi
# This exact version, which Homebrew cannot promise.
if [ "$(espflash --version 2>/dev/null)" != "espflash $ESPFLASH_VERSION" ]; then
  curl -fsSL -o "$tmp/espflash.zip" \
    "https://github.com/esp-rs/espflash/releases/download/v$ESPFLASH_VERSION/espflash-aarch64-apple-darwin.zip"
  echo "$ESPFLASH_SHA256  $tmp/espflash.zip" | shasum -a 256 -c -
  unzip -q "$tmp/espflash.zip" -d "$tmp"
  install -m 755 "$tmp/espflash" "$HOME/.cargo/bin/espflash"
fi

xtensa_ok || espup install --targets esp32 --toolchain-version "$XTENSA_VERSION" \
  --stable-version "$RUST_VERSION" --name esp
xtensa_ok || { echo "the esp toolchain is not version $XTENSA_VERSION" >&2; exit 1; }
echo "Toolchains ready."
