# Sourced by the other scripts: pinned versions and paths.
RUST_VERSION=1.100.1
XTENSA_VERSION=1.100.0.0
RUSTUP_VERSION=1.29.4
RUSTUP_SHA256=217d1f3386b158fa54c14e234bf59b060abfb955d511e2603e94ace0467796f8
ESPUP_VERSION=0.19.0
ESPUP_SHA256=e18e722774b5fa2e8de73753ffe14370a621af7366ad5bdb73d7c42054fa2cdd
ESPFLASH_VERSION=4.7.0
ESPFLASH_SHA256=4313a4cf3e05036d4e1d8edeef938a11661eb5b9ba5759cabbf48ad4f6fbc180
# Espressif's emulator, only for tests on this computer. Optional.
QEMU_VERSION=9.2.2-20261109
QEMU_SHA256=35d0b68908c90697f997543e0c604d4462b46abff7c4bcb07ba513dcc300c792
QEMU_FOLDER=${XDG_CACHE_HOME:-$HOME/.cache}/auris/qemu-esp-develop-$QEMU_VERSION
RISCV_TARGET=riscv32imac-unknown-none-elf

export RUSTUP_AUTO_INSTALL=0
export PATH="$HOME/.cargo/bin:/opt/homebrew/opt/rustup/bin:$PATH"
if [ -f "$HOME/export-esp.sh" ]; then . "$HOME/export-esp.sh"; fi

# Sets `port` to $PORT, or to the only USB serial adapter there is.
find_port() {
  port=${PORT:-}
  if [ -z "$port" ]; then
    local found
    found=$(ls /dev/cu.usbserial* /dev/cu.wchusbserial* /dev/cu.SLAB_USBtoUART* 2>/dev/null || true)
    if [ -z "$found" ] || [ "$(wc -l <<<"$found")" -ne 1 ]; then
      echo "Set PORT to the board's serial port. Found: ${found:-none}" >&2
      return 1
    fi
    port=$found
  fi
}

# Fails if a program that did not ask for the board is using it. Needs `port`.
check_port() {
  local user
  user=$(lsof -t "$port" 2>/dev/null | head -1 || true)
  if [ -n "$user" ]; then
    echo "$port is in use by $(ps -o command= -p "$user")" >&2
    return 1
  fi
}

# espup writes no version file we rely on; ask the compiler itself.
xtensa_ok() { rustc +esp --version 2>/dev/null | grep -qF "($XTENSA_VERSION)"; }
