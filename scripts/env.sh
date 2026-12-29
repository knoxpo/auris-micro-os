# Sourced by the other scripts: pinned versions, paths and the board's port.
. "$(dirname "${BASH_SOURCE[0]}")/versions.env"
QEMU_FOLDER=${XDG_CACHE_HOME:-$HOME/.cache}/auris/qemu-esp-develop-$QEMU_VERSION
RISCV_TARGET=riscv32imac-unknown-none-elf

export RUSTUP_AUTO_INSTALL=0
# Where `auris setup` puts its tools.
AURIS_TOOLS=${AURIS_HOME:-$HOME/.auris}
# This folder holds only the pinned espflash, which has to win over any other version.
export PATH="$AURIS_TOOLS/tools/espflash-$ESPFLASH_VERSION:$HOME/.cargo/bin:/opt/homebrew/opt/rustup/bin:$PATH"
for file in "$HOME/export-esp.sh" "$AURIS_TOOLS/export-esp.sh"; do
  if [ -f "$file" ]; then . "$file"; fi
done

# Sets `layout` to $AURIS_PROFILE: nano, lite-1m, lite-512k or micro. Without it, it is micro. Also sets
# `layout_args`, which goes to Cargo without quotes and is empty for micro. The feature of the chip package
# reaches every program that is built together with the bootloader.
choose_layout() {
  layout=${AURIS_PROFILE:-micro}
  case $layout in
    micro) layout_args= ;;
    nano | lite-1m | lite-512k) layout_args="--features auris-chip-esp32/$layout" ;;
    *)
      echo "AURIS_PROFILE is $layout, but has to be nano, lite-1m, lite-512k or micro" >&2
      return 2
      ;;
  esac
}

# Runs auris-pack from the root of the repository.
pack() { cargo run --quiet --locked --target-dir target/host -p auris-pack -- "$@"; }

# Prints one number of the chosen layout, such as `slot_b`.
of_layout() {
  local facts
  facts=$(pack show "$layout") || return
  awk -v name="$1" '$1 == name { print $2 }' <<<"$facts"
}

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

# Keeps only printable characters, tabs and line ends of its input.
printable() {
  local at_once=
  # Without a terminal behind it, `tr` keeps its output for a while, and a request to press a button comes too late. That of
  # Linux has no option against it.
  if LC_ALL=C tr -ucd a </dev/null >/dev/null 2>&1; then at_once=-u; fi
  LC_ALL=C tr $at_once -cd "\11\12\40-\176"
}
