#!/bin/bash
# The whole way of a package through a private registry, which this script makes itself: publishes a
# driver with `auris publish`, adds it with `auris add` to a new project outside this repository,
# builds that for the ESP32 with `auris build`, and runs it in Espressif's emulator with a simulated
# sensor. Then it updates and yanks a version, and changes a package, which has to be refused.
# Last, it publishes `auris-device` and both drivers of the light sensors into a second registry, builds
# one program with one sensor and then with the other, and checks what is refused so that there is only
# one copy of `auris-device`. The emulator has no light sensor.
# Uses no network, no settings of Cargo or Git and no registry of this computer, and no board.
# Without the emulator, which `setup.sh emulator` gets, it says SKIPPED and does the rest.
set -euo pipefail
cd "$(dirname "$0")/.."
. scripts/env.sh
repo=$PWD
work=${TMPDIR:-/tmp}
work=${work%/}/auris-registry-$(cksum <<<"$repo" | cut -d' ' -f1)
# The project gets the same folder every time, so that the next run is quick.
export CARGO_TARGET_DIR=$repo/target/registry
export AURIS_HOME=$work/auris-home
auris=$repo/target/host/debug/auris
packages=$work/packages
index=$packages/index/ac/me/acme-distance
result=$CARGO_TARGET_DIR/auris
qemu=$QEMU_FOLDER/qemu/bin/qemu-system-xtensa
device=$work/device

fail() { echo "FAILED: $*"; exit 1; }

cargo build --locked -p auris-cli -p auris-pack --target-dir target/host
layout=micro
flash_size=$(of_layout size)
program=$CARGO_TARGET_DIR/xtensa-esp32-none-elf/release/device
rm -rf "$work" "$program" "$result/flash.bin"
mkdir -p "$work/home" "$work/cargo/registry" "$packages/index" "$work/distance/src" "$work/script/src"
# A copy, because Cargo unpacks the packages of the registry beside the others.
for part in cache index; do
  cp -R "${CARGO_HOME:-$HOME/.cargo}/registry/$part" "$work/cargo/registry/$part"
done
export RUSTUP_HOME=${RUSTUP_HOME:-$HOME/.rustup}
export HOME=$work/home CARGO_HOME=$work/cargo CARGO_NET_OFFLINE=true
cat >"$CARGO_HOME/config.toml" <<END
[registries.auris-private]
index = "sparse+https://packages.example.com/index/"
[source.auris-private]
registry = "sparse+https://packages.example.com/index/"
replace-with = "checkout"
[source.checkout]
local-registry = "$packages"
END
export GIT_CONFIG_NOSYSTEM=1 GIT_CONFIG_GLOBAL=$work/gitconfig
printf '[user]\nname = Test\nemail = test@example.com\n[init]\ndefaultBranch = main\n' >"$GIT_CONFIG_GLOBAL"
commit() { (cd "$1" && git init -q && git add -A && git commit -q -m Start); }
# Others can only make the same package again with its Cargo.lock.
commit_package() { (cd "$1" && rustup run "$ESP" cargo generate-lockfile -q) && commit "$1"; }
publish() { (cd "$1" && "$auris" publish); }
# Runs `auris` and expects this exit code and text. Usage: refuses <code> <text> <command>...
refuses() {
  local code=0 out
  out=$("$auris" "${@:3}" 2>&1) || code=$?
  echo "$out" | tail -4
  [ "$code" -eq "$1" ] || { echo "$out"; fail "exit code $code instead of $1"; }
  grep -qF -- "$2" <<<"$out" || { echo "$out"; fail "no message: $2"; }
}
# The version of the driver that the project has. Its Cargo.lock names it.
locked() { sed -n '/^name = "acme-distance"$/{n;s/^version = "\(.*\)"$/\1/p;}' "${1:-.}/Cargo.lock"; }
# As on a computer that never had the driver. One that has unpacked it does not look again.
forget() { rm -rf "$CARGO_HOME"/registry/src/*/acme-distance-*; }

echo acme >"$packages/prefix"
echo '{"dl":"https://packages.example.com/{crate}-{version}.crate"}' >"$packages/index/config.json"
commit "$packages"
# For every `auris` from here on.
export AURIS_CHECKOUT=$packages

# The driver for a distance sensor, as a package of somebody else.
cp drivers/vl53l0x/src/lib.rs "$work/distance/src"
{
  printf '[package]\nname = "acme-distance"\nversion = "1.0.0"\nedition = "2024"\nlicense = "MIT"\n'
  printf 'description = "A driver"\npublish = ["auris-private"]\n\n'
  sed -n '/^\[package\.metadata\.auris\]/,/^\[lib\]/p' drivers/vl53l0x/Cargo.toml
  printf 'doctest = false\n[dependencies]\nembedded-hal = "1"\n'
} >"$work/distance/Cargo.toml"
echo target >"$work/distance/.gitignore"
commit_package "$work/distance"
publish "$work/distance"

# One whose build script leaves a file behind.
printf '[package]\nname = "acme-script"\nversion = "1.0.0"\nedition = "2024"\nlicense = "MIT"\ndescription = "A test"\npublish = ["auris-private"]\n[package.metadata.auris]\nschema = 1\nkind = "library"\n' >"$work/script/Cargo.toml"
echo '#![no_std]' >"$work/script/src/lib.rs"
echo "fn main() { std::fs::write(\"$work/ran\", \"\").unwrap() }" >"$work/script/build.rs"
commit_package "$work/script"
publish "$work/script"
rm "$work/ran"

cd "$work"
"$auris" new device --profile micro --target esp32-wroom-32 --os-path "$repo"
cd "$device"
mkdir "$work/before"
cp Cargo.toml Cargo.lock "$work/before"
refuses 2 "when it is built: acme-script 1.0.0, with a build script" add acme-script
[ ! -e "$work/ran" ] || fail "the build script ran"
cmp Cargo.toml "$work/before/Cargo.toml" && cmp Cargo.lock "$work/before/Cargo.lock"

# From here on, the project refuses code for this computer. It gets such a package without Auris.
sed -i.bak '/^\[app\]/i\
build_scripts = "refuse"\
' auris.toml
rm auris.toml.bak
script='build_scripts is "refuse", but acme-script 1.0.0 from auris-private has a build script'
refuses 1 "$script" add acme-script --allow-build-scripts
rustup run "$ESP" cargo add --quiet acme-script --registry auris-private
refuses 1 "$script" build
[ ! -e "$work/ran" ] || fail "the build script ran"
[ ! -e "$program" ] || fail "something was compiled"
# The same if only a flag for the compiler brings it, from the environment or from the project.
sed -i.bak 's/^acme-script = /[target."cfg(special)".dependencies]\
&/' Cargo.toml
rm Cargo.toml.bak
RUSTFLAGS="--cfg special" refuses 1 "$script" build
cp .cargo/config.toml "$work/before/config.toml"
sed -i.bak '/^\[build\]/a\
rustflags = ["--cfg", "special"]\
' .cargo/config.toml
rm .cargo/config.toml.bak
refuses 1 "$script" build
cp "$work/before/config.toml" .cargo
[ ! -e "$work/ran" ] || fail "the build script ran"
[ ! -e "$program" ] || fail "something was compiled"
cp "$work/before/Cargo.toml" "$work/before/Cargo.lock" .

out=$("$auris" add acme-distance 2>&1)
echo "$out"
grep -qF "driver, needs an I2C bus, fits esp32 and micro" <<<"$out" || fail "the driver was not described"
# The packages of Auris itself have no part in it, and the settings of the project stay.
diff "$work/before/Cargo.toml" Cargo.toml | grep '^[<>]' >"$work/diff" || true
[ "$(cat "$work/diff")" = '> acme-distance = { version = "1.0.0", registry = "auris-private" }' ] ||
  { cat "$work/diff"; fail "Cargo.toml has other changes"; }

# A project whose Auris is from before auris-device: a version 1 driver is added, and no entry is written.
mkdir -p "$work/old-auris/crates/auris/src"
printf '[package]\nname = "auris"\nversion = "0.0.1"\nedition = "2024"\n[features]\nesp32 = []\n' >"$work/old-auris/crates/auris/Cargo.toml"
echo '#![no_std]' >"$work/old-auris/crates/auris/src/lib.rs"
(cd "$work" && "$auris" new old --profile micro --target esp32-wroom-32 --os-path "$repo")
(
  cd "$work/old"
  sed -i.bak -e "s|path = \"$repo/crates/auris\"|path = \"$work/old-auris/crates/auris\"|" \
    -e '/^# Drivers from the registry use/,+2d' Cargo.toml
  rm Cargo.toml.bak Cargo.lock
  "$auris" add acme-distance
  grep -qF 'acme-distance = ' Cargo.toml && ! grep -qF auris-device Cargo.toml || { cat Cargo.toml; fail "the old project got an entry"; }
)

# A sensor made of code, which is always 1234 mm away. The driver from the registry measures with it.
sed -i.bak 's/^    let mut next = /    measure();\n&/' src/main.rs
rm src/main.rs.bak
cat >>src/main.rs <<'END'

fn measure() {
    match acme_distance::Vl53l0x::new(Sensor { ready: false }).measure(&mut NoWait) {
        Ok(distance) => println!("the driver measured {} mm", distance.millimeters),
        Err(error) => println!("FAIL {error:?}"),
    }
}

struct Sensor {
    ready: bool,
}
impl embedded_hal::i2c::ErrorType for Sensor {
    type Error = core::convert::Infallible;
}
impl embedded_hal::i2c::I2c for Sensor {
    fn transaction(
        &mut self,
        address: u8,
        parts: &mut [embedded_hal::i2c::Operation],
    ) -> Result<(), Self::Error> {
        use embedded_hal::i2c::Operation::{Read, Write};
        assert_eq!(address, 0x29);
        match parts {
            // It starts to measure, or takes its report back.
            [Write([0x00, 1])] => self.ready = true,
            [Write([0x0B, 1])] => self.ready = false,
            [Write([_, _])] => {}
            [Write([0xC0]), Read(model)] => model.fill(0xEE),
            [Write([0x13]), Read(report)] => report.fill(if self.ready { 4 } else { 0 }),
            [Write([0x14]), Read(answer)] => {
                answer[0] = 11 << 3;
                answer[10..].copy_from_slice(&1234u16.to_be_bytes());
            }
            _ => panic!("the sensor does not know this"),
        }
        Ok(())
    }
}
struct NoWait;
impl embedded_hal::delay::DelayNs for NoWait {
    fn delay_ns(&mut self, _: u32) {}
}
END
"$auris" add embedded-hal --registry crates-io
# It has packages with build scripts and macros, but only those that Auris brings.
"$auris" build --locked
/usr/bin/python3 -I - "$result/report.json" <<'END'
import json, sys
packages = {p["name"]: p for p in json.load(open(sys.argv[1]))["packages"]}
assert packages["acme-distance"]["flash_bytes"] > 100, packages["acme-distance"]
END
cp "$result/flash.bin" "$work/flash.bin"
if "$qemu" --version >/dev/null 2>&1; then
  /usr/bin/python3 -I "$repo/scripts/emulator.py" "$qemu" "$work/flash.bin" "$flash_size" 120 \
    "the driver measured 1234 mm" | grep -v "^hello, running for"
else
  echo "SKIPPED: the emulator is not installed, so the image with the driver was built and not run"
fi

# A package of crates.io whose name the registry has as well.
mkdir -p "$packages/index/em/be"
touch "$packages/index/em/be/embedded-hal"
refuses 1 "embedded-hal comes from crates.io, but its name belongs to auris-private" build --locked
[ ! -e "$result/flash.bin" ] || fail "an old flash.bin is still there"
rm -r "$packages/index/em"

# One that only the build script uses, while an old Cargo.lock without it stands beside the project.
mkdir -p "$work/right" "$packages/index/it/oa" other
cp Cargo.toml Cargo.lock auris.toml "$work/right"
touch "$packages/index/it/oa/itoa"
sed -i.bak '/^build_scripts/d' auris.toml
rm auris.toml.bak
printf '\n[target."cfg(unix)".build-dependencies]\nitoa = "1"\n' >>Cargo.toml
refuses 1 "itoa comes from crates.io, but its name belongs to auris-private" build
mv Cargo.lock other
cp "$work/right/Cargo.lock" .
printf '\n[resolver]\nlockfile-path = "%s/other/Cargo.lock"\n' "$device" >>.cargo/config.toml
refuses 1 "because --locked was passed" build
cmp Cargo.lock "$work/right/Cargo.lock"
rm -r "$packages/index/it" other
cp "$work/before/config.toml" .cargo

# A package with a build script that only programs for this computer need does not stop the build.
cp "$work/right/Cargo.toml" "$work/right/Cargo.lock" "$work/right/auris.toml" .
printf '\n[target."cfg(unix)".dependencies]\nacme-script = { version = "1", registry = "auris-private" }\n' >>Cargo.toml
"$auris" build
[ ! -e "$work/ran" ] || fail "the build script ran"
cp "$work/right/Cargo.toml" "$work/right/Cargo.lock" .

# A new version, which turns out to be bad.
sed -i.bak 's/^version = "1.0.0"/version = "1.1.0"/' "$work/distance/Cargo.toml"
rm "$work/distance/Cargo.toml.bak"
commit_package "$work/distance"
publish "$work/distance"
rustup run "$ESP" cargo update --quiet acme-distance
[ "$(locked)" = 1.1.0 ] || fail "the update did not come"
"$auris" build --locked
sed -i.bak '/"vers":"1.1.0"/s/"yanked":false/"yanked":true/' "$index"
rm "$index.bak"
[ "$(grep -c '"yanked":true' "$index")" = 1 ] || fail "nothing was yanked"
commit "$packages"
# A project that has it still builds, also on a computer that never had it.
forget
"$auris" build --locked
(cd "$work" && "$auris" new other --profile micro --target esp32-wroom-32 --os-path "$repo")
(cd "$work/other" && "$auris" add acme-distance)
[ "$(locked "$work/other")" = 1.0.0 ] || fail "a new project got the yanked version"
rustup run "$ESP" cargo update --quiet acme-distance
[ "$(locked)" = 1.0.0 ] || fail "the update did not leave the yanked version"

# Somebody changes a version that is there already, first only the package.
crate=$packages/acme-distance-1.0.0.crate
sha256() { /usr/bin/python3 -I -c 'import hashlib, sys; print(hashlib.sha256(open(sys.argv[1], "rb").read()).hexdigest())' "$1"; }
right=$(sha256 "$crate")
mkdir "$work/changed"
tar -xzf "$crate" -C "$work/changed"
echo "// changed" >>"$work/changed/acme-distance-1.0.0/src/lib.rs"
tar -czf "$crate" -C "$work/changed" acme-distance-1.0.0
forget
refuses 1 "failed to verify the checksum of \`acme-distance v1.0.0" build --locked
# And then its checksum in the index too. Only the Cargo.lock of the project still knows better.
sed -i.bak "s/$right/$(sha256 "$crate")/" "$index"
rm "$index.bak"
forget
cp Cargo.lock "$work/before"
refuses 1 "(registry \`auris-private\`)\` changed between lock files" build --locked
refuses 1 "(registry \`auris-private\`)\` changed between lock files" build
cmp Cargo.lock "$work/before/Cargo.lock"
git -C "$packages" checkout -q .
forget
"$auris" build --locked
cmp "$result/flash.bin" "$work/flash.bin" || fail "the first version gave another image"

# The light sensors, in a registry whose names start with auris-, as those of Auris do.
packages=$work/auris-packages
address=sparse+https://packages.example.com/index/
mkdir -p "$packages/index" "$work/auris/crates" "$work/sensors"
echo auris >"$packages/prefix"
cp "$work/packages/index/config.json" "$packages/index"
commit "$packages"
sed -i.bak "s|^local-registry = .*|local-registry = \"$packages\"|" "$CARGO_HOME/config.toml"
rm "$CARGO_HOME/config.toml.bak"
export AURIS_CHECKOUT=$packages
# A copy of what Auris publishes itself, so that this also works before a change is committed.
sed -e 's|^members = .*|members = ["crates/device"]|' -e '/^exclude = /d' -e '/^default-members = /d' \
  "$repo/Cargo.toml" >"$work/auris/Cargo.toml"
cp -R "$repo/crates/device" "$work/auris/crates"
echo target >"$work/auris/.gitignore"
commit_package "$work/auris"
for name in bh1750 veml7700; do
  from=$repo/examples/packages/$name to=$work/sensors/$name
  mkdir "$to"
  cp -R "$from/src" "$from/README.md" "$from/LICENSE-MIT" "$from/LICENSE-APACHE" "$from/Cargo.lock" "$to"
  sed -e "s|\.\./\.\./\.\./crates/device|$work/auris/crates/device|g" \
    -e "s|sparse+https://packages.auris.knoxpo.com/index/|$address|" "$from/Cargo.toml" >"$to/Cargo.toml"
  echo target >"$to/.gitignore"
  commit "$to"
done
# Publishes the package in this folder and expects a refusal with this text.
unpublished() {
  local code=0 out
  out=$(publish "$1" 2>&1) || code=$?
  echo "$out" | tail -4
  [ "$code" -ne 0 ] && grep -qF -- "$2" <<<"$out" || { echo "$out"; fail "publish did not say: $2"; }
  [ -z "$(git -C "$packages" status --porcelain)" ] || fail "the registry was changed"
}
unpublished "$work/sensors/bh1750" "auris-device is not in auris-private yet. Publish it first"
publish "$work/auris/crates/device"
# A driver whose Cargo.toml does not say what its code has.
cp -R "$work/sensors/bh1750" "$work/sensors/wrong"
rm -rf "$work/sensors/wrong/.git"
sed -i.bak -e 's/^name = "auris-bh1750"/name = "auris-wrong"/' -e 's/bind\.bus\]/bind.wire]/' \
  "$work/sensors/wrong/Cargo.toml"
sed -i.bak 's/^name = "auris-bh1750"/name = "auris-wrong"/' "$work/sensors/wrong/Cargo.lock"
rm "$work/sensors/wrong/"*.bak
commit "$work/sensors/wrong"
unpublished "$work/sensors/wrong" "a board module of auris-wrong does not compile"
publish "$work/sensors/bh1750"
publish "$work/sensors/veml7700"

# `auris publish` compiles the board module with the versions that the author has, and takes no newer one.
helper=$work/helper
mkdir -p "$helper/src"
printf '[package]\nname = "auris-helper"\nversion = "1.0.0"\nedition = "2024"\nlicense = "MIT"\ndescription = "A test"\npublish = ["auris-private"]\n[package.metadata.auris]\nschema = 1\nkind = "library"\n' >"$helper/Cargo.toml"
echo '#![no_std]' >"$helper/src/lib.rs"
echo target >"$helper/.gitignore"
commit_package "$helper"
publish "$helper"
locked=$work/sensors/locked
cp -R "$work/sensors/bh1750" "$locked"
rm -rf "$locked/.git" "$locked/target"
sed -i.bak -e 's/^name = "auris-bh1750"/name = "auris-locked"/' \
  -e "s|^\[dependencies\]|&\\
auris-helper = { version = \"1\", registry-index = \"$address\" }|" "$locked/Cargo.toml"
rm "$locked/Cargo.toml.bak"
commit_package "$locked"
sed -i.bak 's/^version = "1\.0\.0"/version = "1.0.1"/' "$helper/Cargo.toml"
rm "$helper/Cargo.toml.bak"
echo "fn main() { std::fs::write(\"$work/newest\", \"\").unwrap() }" >"$helper/build.rs"
commit_package "$helper"
publish "$helper"
rm -f "$work/newest"
publish "$locked"
[ ! -e "$work/newest" ] || fail "publish ran the build script of a version that the author does not have"

# A newer auris-device than the one of this Auris, and a driver that needs it.
cp -R "$work/auris" "$work/newer"
sed -i.bak 's/^version = "0\.1\.0"/version = "0.2.0"/' "$work/newer/crates/device/Cargo.toml"
rm "$work/newer/crates/device/Cargo.toml.bak"
commit_package "$work/newer"
publish "$work/newer/crates/device"
sed -i.bak -e 's/^version = "0\.1\.0"/version = "0.2.0"/' \
  -e "s|version = \"0\.1\", path = \"$work/auris/|version = \"0.2\", path = \"$work/newer/|" \
  -e "s|path = \"$work/auris/|path = \"$work/newer/|" "$work/sensors/veml7700/Cargo.toml"
rm "$work/sensors/veml7700/Cargo.toml.bak"
(cd "$work/sensors/veml7700" && rustup run "$ESP" cargo update -q -p auris-device)
git -C "$work/sensors/veml7700" commit -qam Newer
publish "$work/sensors/veml7700"

(cd "$work" && "$auris" new light --profile micro --target esp32-wroom-32 --os-path "$repo")
cd "$work/light"
program=$CARGO_TARGET_DIR/xtensa-esp32-none-elf/release/light
rm -f "$program"
cp "$repo/examples/light.rs" src/main.rs
sensor() { cp "$repo/examples/esp32/light-$1/boards/room.toml" boards/light.toml; }
# Usage: measures <line of the limits of the sensor>
measures() {
  "$auris" build
  if "$qemu" --version >/dev/null 2>&1; then
    local out
    out=$(/usr/bin/python3 -I "$repo/scripts/emulator.py" "$qemu" "$result/flash.bin" "$flash_size" 120 "light done")
    grep -qF "$1" <<<"$out" || { echo "$out"; fail "the image does not say: $1"; }
    grep "light done\|^up to" <<<"$out"
  else
    echo "SKIPPED: the emulator is not installed, so the image was built and not run"
  fi
}
cp Cargo.toml "$work/before/light.toml"
"$auris" add auris-bh1750@0.1
# The driver, and the entry for the address of this registry.
diff "$work/before/light.toml" Cargo.toml | grep '^>' >"$work/diff" || true
grep -qF "[patch.\"$address\"]" "$work/diff" && grep -qF "auris-device = { path = \"$repo/crates/device\" }" "$work/diff" &&
  grep -qF 'auris-bh1750 = ' "$work/diff" || { cat "$work/diff"; fail "auris add did not write the entry"; }
sensor bh1750
measures "up to 27306 lx"
cp "$result/flash.bin" "$work/bh1750.bin"

# Another sensor: the dependency and the board file, and the program stays.
"$auris" add auris-veml7700@0.1.0
[ "$(grep -c "^auris-device = " Cargo.toml)" = 2 ] || fail "the entry was written again"
sed -i.bak '/^auris-bh1750 = /d' Cargo.toml
rm Cargo.toml.bak
sensor veml7700
measures "up to 12351 lx"
cmp -s "$result/flash.bin" "$work/bh1750.bin" && fail "both sensors gave the same image"
cmp -s "$repo/examples/light.rs" src/main.rs || fail "the program was changed"
cp Cargo.toml Cargo.lock "$work/before"

# A driver that needs a newer auris-device than this Auris has.
refuses 1 "needs auris-device 0.2.0, which this Auris does not have. Update Auris" add auris-veml7700@0.2.0
cmp Cargo.toml "$work/before/Cargo.toml" && cmp Cargo.lock "$work/before/Cargo.lock"
# A second copy: without the entry for the registry, the driver takes the one from there.
sed -i.bak "\|^\[patch.\"$address\"\]|,+1d" Cargo.toml
rm Cargo.toml.bak
refuses 1 "so the program would have a second copy of it" build
refuses 1 "auris-device = { path = \"$repo/crates/device\" }" build
[ ! -e "$result/flash.bin" ] || fail "an image was built with two copies"
# The lines of the message put it right.
printf '\n[patch."%s"]\nauris-device = { path = "%s/crates/device" }\n' "$address" "$repo" >>Cargo.toml
"$auris" build
# An entry with another tag than that of auris.
sed -i.bak "s|^auris-device = .*|auris-device = { git = \"https://example.com/auris\", tag = \"v0.0.0\" }|" Cargo.toml
rm Cargo.toml.bak
refuses 1 "auris-device does not come from the same place as auris" build
refuses 1 "Cargo.toml:$(grep -n -m1 '^auris-device = ' Cargo.toml | cut -d: -f1):" build
rm -rf "$work"
echo "ok"
