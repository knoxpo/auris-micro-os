#!/bin/bash
# Gate D-01: makes a project outside this repository that takes a driver in Rust and a driver in C
# as packages, from folders of their own, and builds it with `auris build`.
# Usage: package_test.sh build, or package_test.sh board to run it on the ESP32 too.
# On the board, each driver measures with a simulated sensor, and then asks for a real one on the
# I2C bus of the chip. With nothing wired to pins 21 and 22, both have to say that nobody answers.
set -euo pipefail
cd "$(dirname "$0")/.."
. scripts/env.sh
repo=$PWD
case ${1:-} in build | board) ;; *) echo "usage: package_test.sh build|board" >&2; exit 2 ;; esac
work=${TMPDIR:-/tmp}
work=${work%/}/auris-packages-$(cksum <<<"$repo" | cut -d' ' -f1)
export CARGO_TARGET_DIR=$repo/target/packages
fail() { echo "FAILED: $*"; exit 1; }
auris() { "$repo/target/host/debug/auris" "$@"; }

cargo build --quiet --locked -p auris-cli --target-dir target/host
rm -rf "$work"
mkdir -p "$work/distance" "$work/climate"
cd "$work"
auris new device --profile micro --target esp32-wroom-32 --os-path "$repo" >/dev/null

# The names are new, so nothing in this repository can stand in for the packages.
cp -R "$repo/drivers/vl53l0x/src" distance
cp -R "$repo/examples/packages/sht3x/src" "$repo/examples/packages/sht3x/build.rs" climate
package() {
  printf '[package]\nname = "%s"\nversion = "1.0.0"\nedition = "2024"\n%s\n[package.metadata.auris]\nschema = 1\nkind = "driver"\nadi = 1\nchips = ["esp32"]\n%s\nheap = false\n[package.metadata.auris.bind.bus]\ntype = "i2c"\n[dependencies]\nembedded-hal = "1"\nauris-device = { path = "'"$repo"'/crates/device" }\n%s\n' "$@" >"$1/Cargo.toml"
}
package distance '' $'stack_bytes = 208\nbuffer_bytes = 12' ''
package climate 'links = "climate"' $'c_code = true\nstack_bytes = 176\nbuffer_bytes = 6' \
  $'[build-dependencies]\nauris-c = { path = "'"$repo"$'/tools/c" }'

cd device
sed -i.bak "s|^auris = .*|&\ndistance = { path = \"$work/distance\" }\nclimate = { path = \"$work/climate\" }|" Cargo.toml
rm Cargo.toml.bak
cat >>boards/device.toml <<'END'
[buses.i2c0]
type = "i2c"
bind = { sda = 21, scl = 22 }
frequency_hz = 100000
pull_up_ohms = 4700
[devices.distance]
driver = "auris-i2c-device"
bind = { bus = "i2c0" }
address = 0x29
[devices.climate]
driver = "auris-i2c-device"
bind = { bus = "i2c0" }
address = 0x44
END
cp "$repo/scripts/package_test.rs" src/main.rs

auris build
/usr/bin/python3 -I - "$CARGO_TARGET_DIR/auris/report.json" <<'END'
import json, sys
packages = {p["name"]: p for p in json.load(open(sys.argv[1]))["packages"]}
for name, c_code in ("distance", False), ("climate", True):
    package = packages[name]
    assert package["in_image"] and package["c_code"] == c_code, package
END
echo "both packages are in the program, and only climate has C code"
[ "$1" = board ] || exit 0

log=$repo/target/packages/board.log
"$repo/scripts/board.sh" "$repo/target/host/debug/auris" flash --no-build --no-input --monitor \
  --seconds 20 --until "package tests done" | tee "$log"
if grep -aq "^FAIL" "$log"; then fail "a check on the board"; fi
[ "$(grep -ac "^pass" "$log")" -eq 5 ] || fail "not all five checks ran"
