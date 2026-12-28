#!/bin/bash
# Publishes a driver with `auris publish` into a private registry that it makes itself, adds it with
# `auris add` to a new project outside this repository, and builds that for the ESP32. Uses no
# network, no settings of Cargo or Git of this computer, and no board.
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
device=$work/device

fail() { echo "FAILED: $*"; exit 1; }

cargo build --locked -p auris-cli --target-dir target/host
rm -rf "$work"
mkdir -p "$work/cargo/registry" "$packages/index" "$work/distance/src" "$work/script/src"
# A copy, because Cargo unpacks the packages of the registry beside the others.
for part in cache index; do
  cp -R "${CARGO_HOME:-$HOME/.cargo}/registry/$part" "$work/cargo/registry/$part"
done
export CARGO_HOME=$work/cargo CARGO_NET_OFFLINE=true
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
commit_package() { (cd "$1" && rustup run esp cargo generate-lockfile -q) && commit "$1"; }

echo acme >"$packages/prefix"
echo '{"dl":"https://packages.example.com/{crate}-{version}.crate"}' >"$packages/index/config.json"
commit "$packages"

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
(cd "$work/distance" && "$auris" publish --checkout "$packages")

# One whose build script leaves a file behind.
printf '[package]\nname = "acme-script"\nversion = "1.0.0"\nedition = "2024"\nlicense = "MIT"\ndescription = "A test"\npublish = ["auris-private"]\n[package.metadata.auris]\nschema = 1\nkind = "library"\n' >"$work/script/Cargo.toml"
echo '#![no_std]' >"$work/script/src/lib.rs"
echo "fn main() { std::fs::write(\"$work/ran\", \"\").unwrap() }" >"$work/script/build.rs"
commit_package "$work/script"
(cd "$work/script" && "$auris" publish --checkout "$packages")
rm "$work/ran"

cd "$work"
"$auris" new device --profile micro --target esp32-wroom-32 --os-path "$repo"
cd "$device"
cp Cargo.toml Cargo.lock "$work"
code=0
out=$("$auris" add acme-script --checkout "$packages" 2>&1) || code=$?
echo "$out"
[ "$code" = 2 ] || fail "exit code $code for a package with a build script"
grep -qF "when it is built: acme-script 1.0.0, with a build script" <<<"$out" || fail "it was not shown"
[ ! -e "$work/ran" ] || fail "the build script ran"
cmp Cargo.toml "$work/Cargo.toml" && cmp Cargo.lock "$work/Cargo.lock"

out=$("$auris" add acme-distance --checkout "$packages" 2>&1)
echo "$out"
grep -qF "driver, needs an I2C bus, fits esp32 and micro" <<<"$out" || fail "the driver was not described"
# The packages of Auris itself have no part in it, and the settings of the project stay.
diff "$work/Cargo.toml" Cargo.toml | grep '^[<>]' >"$work/diff" || true
[ "$(cat "$work/diff")" = '> acme-distance = { version = "1.0.0", registry = "auris-private" }' ] ||
  { cat "$work/diff"; fail "Cargo.toml has other changes"; }

cat >>src/main.rs <<'END'

/// Keeps the driver in the program, for any I2C bus.
#[used]
static MEASURE: fn(&mut Bus, &mut Bus) -> bool =
    |bus, delay| acme_distance::Vl53l0x::new(bus).measure(delay).is_ok();
struct Bus;
impl embedded_hal::i2c::ErrorType for Bus {
    type Error = core::convert::Infallible;
}
impl embedded_hal::i2c::I2c for Bus {
    fn transaction(
        &mut self,
        _: u8,
        parts: &mut [embedded_hal::i2c::Operation],
    ) -> Result<(), Self::Error> {
        for part in parts {
            if let embedded_hal::i2c::Operation::Read(bytes) = part {
                // The compiler must not know the answer, or it leaves the driver out.
                bytes.fill_with(|| core::hint::black_box(1));
            }
        }
        Ok(())
    }
}
impl embedded_hal::delay::DelayNs for Bus {
    fn delay_ns(&mut self, _: u32) {}
}
END
"$auris" add embedded-hal --registry crates-io --checkout "$packages"
"$auris" build --locked
/usr/bin/python3 -I - "$CARGO_TARGET_DIR/auris/report.json" <<'END'
import json, sys
packages = {p["name"]: p for p in json.load(open(sys.argv[1]))["packages"]}
# More than the empty shell of it, which has 3 bytes.
assert packages["acme-distance"]["flash_bytes"] > 100, packages["acme-distance"]
END
[ -s "$CARGO_TARGET_DIR/auris/flash.bin" ] || fail "there is no flash.bin"
rm -rf "$work"
echo "ok"
