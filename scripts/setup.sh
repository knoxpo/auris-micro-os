#!/bin/bash
# Installs the pinned toolchains. Safe to run again. Apple silicon Macs only for now.
set -euo pipefail
cd "$(dirname "$0")/.."
. scripts/env.sh

[ "$(uname -sm)" = "Darwin arm64" ] || { echo "setup.sh supports Apple silicon Macs only" >&2; exit 1; }
command -v rustup >/dev/null || brew install rustup
command -v espflash >/dev/null || brew install espflash

rustup toolchain install "$RUST_VERSION" --profile minimal \
  --component clippy --component rustfmt --target "$RISCV_TARGET"

if [ "$(espup --version 2>/dev/null)" != "espup $ESPUP_VERSION" ]; then
  tmp=$(mktemp -d)
  trap 'rm -rf "$tmp"' EXIT
  curl -fsSL -o "$tmp/espup" \
    "https://github.com/esp-rs/espup/releases/download/v$ESPUP_VERSION/espup-aarch64-apple-darwin"
  echo "$ESPUP_SHA256  $tmp/espup" | shasum -a 256 -c -
  mkdir -p "$HOME/.cargo/bin"
  install -m 755 "$tmp/espup" "$HOME/.cargo/bin/espup"
fi

xtensa_ok || espup install --targets esp32 --toolchain-version "$XTENSA_VERSION" \
  --stable-version "$RUST_VERSION" --name esp
xtensa_ok || { echo "the esp toolchain is not version $XTENSA_VERSION" >&2; exit 1; }
echo "Toolchains ready."
