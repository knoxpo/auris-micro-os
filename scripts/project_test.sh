#!/bin/bash
# Makes a project with `auris new` outside this repository, builds it with `auris build`, and
# checks the result, the refusals, what `auris flash` would write, and what `auris doctor` says.
# Never touches a board.
set -euo pipefail
cd "$(dirname "$0")/.."
. scripts/env.sh
repo=$PWD
work=${TMPDIR:-/tmp}
work=${work%/}/auris-check-$(cksum <<<"$repo" | cut -d' ' -f1)
project=$work/device
# The compiled packages stay in target/, and the project gets the same folder every time, so
# that the next run is quick.
export CARGO_TARGET_DIR=$repo/target/project
result=$CARGO_TARGET_DIR/auris

fail() { echo "FAILED: $*"; exit 1; }

# `auris build` has to find the linker itself, so take away what export-esp.sh has set.
plain_path=$(tr : '\n' <<<"$PATH" | grep -v xtensa-esp-elf | paste -sd : -)
if PATH=$plain_path command -v xtensa-esp32-elf-gcc; then fail "the linker is still in PATH"; fi
auris() { env -u LIBCLANG_PATH PATH="${fake:-}$plain_path" "$repo/target/host/debug/auris" "$@"; }

# Runs `auris build` and expects this exit code and text. Usage: refuses <code> <text> [option]
refuses() {
  local code=0 out
  out=$(auris build "${@:3}" 2>&1) || code=$?
  echo "$out" | tail -4
  [ "$code" -eq "$1" ] || fail "exit code $code instead of $1"
  grep -qF -- "$2" <<<"$out" || { echo "$out"; fail "no message: $2"; }
  # Nobody should flash the last good program by mistake.
  [ ! -e "$result/flash.bin" ] || fail "an old flash.bin is still there"
}

# A program must not hold the paths of the computer that built it.
no_paths() {
  local path
  LC_ALL=C grep -qaF "hello, running for" "$1" || fail "$1 is not the hello program"
  for path in "$HOME" "$repo" auris-check- .cargo/registry; do
    if LC_ALL=C grep -aoF -m1 -- "$path" "$1"; then fail "$1 contains a path of this computer"; fi
  done
}

cargo build --locked -p auris-cli --target-dir target/host
rm -rf "$work" "$result/flash.bin"
mkdir "$work"
cd "$work"
auris new device --profile micro --target esp32-wroom-32 --os-path "$repo"
cd "$project"

# `auris doctor` with the real programs. It must not touch the new Cargo.lock.
out=$(auris doctor)
echo "$out"
grep -qF "Auris release     local copy in $repo" <<<"$out" || fail "it did not check the release"
cmp Cargo.lock "$repo/Cargo.lock"
# A rustup without toolchains, in a folder that asks for one. It must not even try to install it,
# which would leave files behind. The address makes sure that nothing is downloaded.
mkdir "$work/rustup" "$work/pinned"
cp "$repo/rust-toolchain.toml" "$work/pinned"
if out=$(
  cd "$work/pinned"
  unset RUSTUP_AUTO_INSTALL
  export RUSTUP_HOME=$work/rustup RUSTUP_DIST_SERVER=http://127.0.0.1:9
  auris doctor 2>&1
); then fail "doctor found no problem"; fi
echo "$out"
grep -qF "problems found with: Rust, ESP32 compiler" <<<"$out" || fail "wrong problems"
[ -z "$(ls -A "$work/rustup")" ] || fail "doctor tried to install a toolchain"
sed 's/^auris = { path = "/&\/no\/such/' Cargo.toml >"$work/moved.toml"
cp Cargo.toml "$work/Cargo.toml"
cp "$work/moved.toml" Cargo.toml
if out=$(auris doctor 2>&1); then fail "doctor found no problem"; fi
grep -qF "Cargo cannot get Auris: failed to load manifest" <<<"$out" || { echo "$out"; fail "wrong problem"; }
cp "$work/Cargo.toml" Cargo.toml

# The copied Cargo.lock does not name the project yet.
refuses 1 "run \`auris build\` once without --locked" --locked
out=$(auris build)
echo "$out"
# From a folder inside the project, with nothing but JSON in the output.
(cd src && auris build --locked --json) |
  /usr/bin/python3 -I -c 'import json, sys; assert json.load(sys.stdin)["ok"]'
cargo check --all-targets --locked

# The flash contents are what scripts/run.sh would write for this program.
built=xtensa-esp32-none-elf/release
"$repo/scripts/flash_file.sh" "$result/bootloader/$built/auris-bootloader-esp32" \
  "$CARGO_TARGET_DIR/$built/device" 0.1.0 "$result/compare"
cmp "$result/flash.bin" "$result/compare/all.img"
no_paths "$result/flash.bin"
no_paths "$CARGO_TARGET_DIR/$built/device"

# Settings for the program change the program, but not the bootloader.
command cp -f "$result/bootloader.bin" "$result/flash.bin" "$work"
CARGO_TARGET_XTENSA_ESP32_NONE_ELF_RUSTFLAGS=-Cdebug-assertions=on \
  CARGO_PROFILE_RELEASE_OPT_LEVEL=3 auris build
cmp "$result/bootloader.bin" "$work/bootloader.bin"
if cmp -s "$result/flash.bin" "$work/flash.bin"; then fail "the settings did not reach the program"; fi

cp Cargo.toml "$work/Cargo.toml"
cp src/main.rs "$work/main.rs"
for version in 0.1.0-beta.1 1.2.65536; do
  sed "s/^version = .*/version = \"$version\"/" "$work/Cargo.toml" >Cargo.toml
  refuses 1 "the version $version in Cargo.toml does not fit"
done
# A program that uses the board module, with `auris build` and with plain Cargo.
cp "$work/Cargo.toml" Cargo.toml
cp boards/device.toml "$work/board.toml"
cat >>boards/device.toml <<'END'

[devices.light]
driver = "auris-gpio-led"
bind = { output = 23 }
END
cat >>src/main.rs <<'END'
auris::board!();
#[used]
static LIGHT: fn() -> Option<auris::wiring::Switch> = || Some(board::Board::take()?.light);
END
auris build
no_paths "$result/flash.bin"
no_paths "$CARGO_TARGET_DIR/$built/device"
# Cargo notices that only the board file has changed.
cargo check --locked
sed -i.bak 's/light/lamp/' boards/device.toml
refuses 1 "no field \`light\` on type"
# A program cannot drive a pin that belongs to a driver.
echo 'pub fn raw(battery: auris::wiring::AnalogInput) { battery.input.output(true) }' >>src/main.rs
refuses 1 "no method named \`output\` found for struct \`WiredPin\`"
sed -i.bak '$d' src/main.rs
sed -i.bak 's/lamp/light/; s/23/34/' boards/device.toml
refuses 1 "boards/device.toml:10: HW-001: output of light has to drive GPIO34"
if out=$(cargo check --locked 2>&1); then fail "Cargo accepted a wrong board"; fi
grep -qF "boards/device.toml:10: HW-001: output of light has to drive GPIO34" <<<"$out" ||
  { echo "$out"; fail "wrong message from Cargo"; }
rm boards/device.toml.bak src/main.rs.bak
cp "$work/board.toml" boards/device.toml
cp "$work/main.rs" src/main.rs

# An empty package with the name of one from Espressif, so that nothing has to be downloaded.
mkdir -p "$work/esp-hal/src"
printf '[package]\nname = "esp-hal"\nversion = "1.3.0"\nedition = "2024"\n' >"$work/esp-hal/Cargo.toml"
echo '#![no_std]' >"$work/esp-hal/src/lib.rs"
sed "s|^auris = .*|&\nesp-hal = { path = \"$work/esp-hal\" }|" "$work/Cargo.toml" >Cargo.toml
refuses 1 "outside the radio driver: esp-hal (used by device)"
cp "$work/Cargo.toml" Cargo.toml

echo 'fn wrong() -> u32 { "text" }' >>src/main.rs
refuses 1 "error[E0308]: mismatched types"
{ cat "$work/main.rs"; echo '#[used] static BIG: [u8; 704 * 1024] = [7; 704 * 1024];'; } >src/main.rs
refuses 4 "but the limit is 704 KiB"
cp "$work/main.rs" src/main.rs

# An espflash that makes random data.
mkdir "$work/bin"
printf '#!/bin/bash\n[ "$1" != --version ] || { echo "espflash 4.7.0"; exit; }\nhead -c 40960 /dev/urandom >"${@: -1}"\n' >"$work/bin/espflash"
chmod +x "$work/bin/espflash"
fake=$work/bin: refuses 1 "is not a program that the ESP32 bootloader can load"

# `auris flash` on a stand-in for the board: a file with the 4 MB of flash, full of old data.
cat >"$work/bin/espflash" <<END
#!/bin/bash
[ "\$1" = write-bin ] || exec "$(command -v espflash)" "\$@"
echo "\${*: -2:1}" >>"$work/writes"
dd if="\${@: -1}" of="$work/board" bs=4096 seek=\$((\${@: -2:1} / 4096)) conv=notrunc 2>/dev/null
END
touch "$work/port"
dd if=/dev/zero bs=4096 count=1024 2>/dev/null | LC_ALL=C tr '\0' '\125' >"$work/board"
fake=$work/bin: auris flash --port "$work/port"
[ "$(paste -sd ' ' "$work/writes")" = "0x20000 0x1000" ] || fail "wrong writes: $(cat "$work/writes")"
/usr/bin/python3 -I - "$work/board" "$result/flash.bin" <<'END'
import sys
board, flash = (open(name, "rb").read() for name in sys.argv[1:])
old = b"\x55" * len(board)
assert len(board) == 4 << 20
assert board[0x1000:0x12000] == flash[0x1000:0x12000]
assert board[0x20000:0x100000] == flash[0x20000:]
# Among others, calibration at 0x12000 and factory data at 0x13000.
for start, end in [(0, 0x1000), (0x12000, 0x20000), (0x100000, len(board))]:
    assert board[start:end] == old[start:end], hex(start)
END
# A program that does not compile is not written, and neither is the last good one.
echo 'fn wrong() -> u32 { "text" }' >>src/main.rs
if fake=$work/bin: auris flash --port "$work/port"; then fail "a broken program was written"; fi
[ "$(wc -l <"$work/writes")" -eq 2 ] || fail "it wrote after a failed build"
cp "$work/main.rs" src/main.rs

# Leaves a good build behind.
auris build
rm -rf "$work"
echo "project tests done"
