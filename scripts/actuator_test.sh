#!/bin/bash
# Builds from actual archives on a clean Cargo home. With no argument, publish
# a disposable copy of all the source packages first. Never accesses a board.
set -euo pipefail
cd "$(dirname "$0")/.."
. scripts/env.sh
repo=$PWD
auris=$repo/target/host/debug/auris
qemu=$QEMU_FOLDER/qemu/bin/qemu-system-xtensa
cargo build --locked -p auris-cli -p auris-pack --target-dir target/host
layout=micro
size=$(of_layout size)
work=$(mktemp -d "${TMPDIR:-/tmp}/auris-actuators.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/cargo/registry" "$work/home"
for part in cache index; do
  cp -R "${CARGO_HOME:-$HOME/.cargo}/registry/$part" "$work/cargo/registry/"
done
export RUSTUP_HOME=${RUSTUP_HOME:-$HOME/.rustup}
export HOME=$work/home CARGO_HOME=$work/cargo CARGO_NET_OFFLINE=true
export AURIS_HOME=$work/home/.auris AURIS_CHECKOUT=$work/registry
export GIT_CONFIG_NOSYSTEM=1 GIT_CONFIG_GLOBAL=$work/gitconfig
printf '[user]\nname = Test\nemail = test@example.com\n[init]\ndefaultBranch = main\n' >"$GIT_CONFIG_GLOBAL"
cat >"$CARGO_HOME/config.toml" <<END
[registries.auris-private]
index = "sparse+https://packages.auris.knoxpo.com/index/"
[source.auris-private]
registry = "sparse+https://packages.auris.knoxpo.com/index/"
replace-with = "checkout"
[source.checkout]
local-registry = "$AURIS_CHECKOUT"
END
commit() { (cd "$1"; git init -q; git add -A; git commit -qm Start); }
if [ "$#" = 1 ]; then
  git clone -q --local "$1" "$AURIS_CHECKOUT"
else
  mkdir -p "$AURIS_CHECKOUT/index"
  echo auris- >"$AURIS_CHECKOUT/prefix"
  echo '{"dl":"https://packages.auris.knoxpo.com/{crate}-{version}.crate"}' >"$AURIS_CHECKOUT/index/config.json"
  commit "$AURIS_CHECKOUT"
  mkdir "$work/packages"
  (cd packages; tar --exclude='./target' -cf - .) | (cd "$work/packages"; tar -xf -)
  commit "$work/packages"
  (
    cd "$work/packages"
    for part in auris-actuator-core sensors/auris-feedback controllers/io auris-pump auris-motor controllers/*; do
      [ "$part" != controllers/io ] || [ ! -e "$AURIS_CHECKOUT/index/au/ri/auris-controller-io" ] || continue
      (cd "$part"; "$auris" publish)
    done
    # A new package that implements an existing wiring profile. The newer
    # release only supports Nano. Micro should discover the older one.
    cp -R controllers/relay controllers/lab-switch
    cd controllers/lab-switch
    sed -i.bak 's/auris-relay/auris-lab-switch/' Cargo.toml
    for version in 1 2; do
      if [ "$version" = 2 ]; then
        sed -i.bak -e 's/^version = "0.1.0-preview.1"/version = "0.2.0"/' -e '/^adi = /a\
profiles = ["nano"]
' Cargo.toml
      fi
      rustup run esp cargo generate-lockfile --offline
      git add ../../Cargo.lock Cargo.toml README.md LICENSE src
      git commit -qm "Lab switch $version"
      "$auris" publish
    done
  )
fi
# The cached registry paths differ between clean homes. Keep each host
# test's libraries and doctests together, even during parallel CI runs.
export CARGO_TARGET_DIR=$work/host
for features in '' '--all-features'; do
  cargo test --quiet --locked --manifest-path packages/Cargo.toml $features
  cargo clippy --locked --manifest-path packages/Cargo.toml --all-targets $features -- -D warnings
done
cargo fmt --manifest-path packages/Cargo.toml --all --check
export CARGO_TARGET_DIR=$repo/target/actuators
if [ "$#" = 0 ]; then export CARGO_TARGET_DIR=$repo/target/actuators-source; fi
cd "$work"
"$auris" new device --os-path "$repo" --profile micro --target esp32-wroom-32
cd device
board=boards/device.toml
cp "$board" ../empty
cp src/main.rs ../hello
cp Cargo.toml ../manifest
report=$CARGO_TARGET_DIR/auris/report.json
settings() {
  printf 'schema = 1\n[app]\nboard = "%s"\nprofile = "%s"\n' "$board" "$1" >auris.toml
  if [ -n "$2" ]; then echo "flash_size = \"$2\"" >>auris.toml; fi
  if [ -n "$3" ]; then printf '[services.actuators]\nmode = "%s"\nruntime = true\n' "$3" >>auris.toml; fi
}
firmware() {
  cat >src/main.rs <<END
#![no_std]
#![no_main]
use auris::{Duration, ThreadCx, println};
auris::board!();
#[auris::main(priority = 5, stack = 8192)]
fn main(cx: ThreadCx) -> ! {
    let mut b = board::Board::take().unwrap();
    $1
    loop {
        println!("actuators ready");
        cx.sleep(Duration::from_millis(100));
    }
}
END
}
build() {
  "$auris" build "$@" >../build.log 2>&1 || { tail -65 ../build.log; exit 1; }
  /usr/bin/python3 -I - "$report" "$board" "$AURIS_CHECKOUT" <<'PY'
import json, pathlib, re, sys
report = json.load(open(sys.argv[1]))
board = open(sys.argv[2]).read()
controllers = ['auris-' + s for s in re.findall(r'controller\s*=\s*"([^"]+)"', board)]
assert sorted(controllers) == sorted(a['controller'] for a in report['actuators'])
assert all(a['version'] == '0.1.0-preview.1' for a in report['actuators'])
compiled = {p['name'] for p in report['packages']}
published = {p.name for p in pathlib.Path(sys.argv[3], 'index/au/ri').iterdir()}
expected = set(controllers) | set(re.findall(r'driver\s*=\s*"([^"]+)"', board))
if controllers:
    expected.update(('auris-actuator-core', 'auris-controller-io'))
if re.search(r'(flow|pressure|level|encoder)\s*=', board):
    expected.add('auris-feedback')
assert compiled & published == expected, (compiled & published, expected)
assert all(b['ok'] for b in report['budgets'])
print(' '.join(controllers) or 'no drivers', [(b['name'], b['bytes'], b['limit_bytes']) for b in report['budgets'][:3]])
PY
}
snapshot() { shasum Cargo.toml Cargo.lock .auris/drivers/{Cargo.toml,src/lib.rs}; }
refuses() {
  local why=$1
  shift
  if "$auris" build "$@" >../failure 2>&1; then echo "Expected rejection for $why"; exit 1; fi
  grep -qF -- "$why" ../failure || { tail -40 ../failure; exit 1; }
  snapshot | cmp ../expected -
}
build
cmp Cargo.toml ../manifest
test ! -e .auris/drivers
settings micro '' manual
cat >>"$board" <<'END'
[devices.drive]
driver = "auris-motor"
controller = "relay"
bind = { output = 18 }
END
firmware 'b.drive.stop().unwrap(); b.update_drive(&cx).unwrap();
    assert!(b.drive.runtime().set_speed(10).is_err());'
build
snapshot >../expected
build --locked
snapshot | cmp ../expected -
if "$qemu" --version >/dev/null 2>&1; then
  cp "$CARGO_TARGET_DIR/auris/flash.bin" ../flash.bin
  /usr/bin/python3 -I "$repo/scripts/emulator.py" "$qemu" ../flash.bin "$size" 120 "actuators ready"
else
  echo "SKIPPED emulator"
fi
sed -i.bak 's/output = 18/output = 19/' "$board"
if "$auris" flash --dry-run --no-build >../failure 2>&1; then exit 1; fi
grep -qF 'board configuration or its driver versions changed' ../failure || { cat ../failure; exit 1; }
mv "$board.bak" "$board"
cp Cargo.toml ../good
cat >>Cargo.toml <<'END'

[dependencies.auris-solenoid]
registry = "auris-private"
version = "=0.1.0-preview.1"
END
snapshot >../expected
refuses 'the board did not select controller auris-solenoid'
mv ../good Cargo.toml
snapshot >../expected
firmware 'b.drive.set_speed(10).unwrap();'
refuses set_speed --locked
cp "$board" ../single
echo 'controller_version = "7.0.0"' >>"$board"
refuses 'no compatible auris-relay'
cp ../single "$board"
cat >>"$board" <<'END'
controller_version = "0.1.0-preview.1"
[devices.second]
driver = "auris-pump"
controller = "relay"
controller_version = "0.2.0"
bind = { output = 19 }
END
refuses 'conflicting versions'
sed -i.bak 's/0.2.0/0.1.0-preview.1/' "$board"
refuses 'out of date' --locked
firmware 'b.drive.stop().unwrap(); b.second.stop().unwrap();'
build
test "$(grep -c '^auris-relay =' .auris/drivers/Cargo.toml)" = 1
cp ../empty "$board"
cat >>"$board" <<'END'
[devices.water]
driver = "auris-pump"
type = "peristaltic"
controller = "drv8833"
controller_version = "0.1.0-preview.1"
bind = { in1 = 18, in2 = 19, flow = 32, pressure = 34, level = 33 }
calibration = { pulses_per_litre = 450, pressure_pa_per_mv = 200, max_pressure_pa = 200000 }
[devices.axis]
driver = "auris-motor"
type = "stepper"
controller = "a4988"
bind = { step = 21, direction = 22, enable = 23 }
END
firmware 'b.water.stop().unwrap(); b.axis.stop().unwrap(); let _ = b.water.status();'
for profile in micro: nano:256KB lite:512KB lite:1MB; do
  settings "${profile%:*}" "${profile#*:}" ''
  echo "$profile"
  build
done
settings micro '' manual
firmware 'b.water.stop().unwrap(); b.axis.stop().unwrap();
    let _ = b.update_water(&cx); b.update_axis(&cx).unwrap();'
build
cp ../empty "$board"
cat >>"$board" <<'END'
[buses.uart1]
type="uart"
baud=115200
bind={tx=17,rx=16}
[devices.drive]
driver="auris-motor"
controller="tmc2209"
bind={step=18,direction=19,enable=21,uart="uart1",fault=34}
[devices.fan]
driver="auris-motor"
controller="esc"
bind={output=22}
[devices.valve]
driver="auris-motor"
controller="servo"
bind={output=23}
[devices.axis]
driver="auris-motor"
controller="drv8825"
bind={step=25,direction=26,ms1=27,ms2=32,ms3=33,encoder=35}
microsteps=32
END
firmware 'b.drive.stop().unwrap(); b.fan.stop().unwrap(); b.valve.stop().unwrap();
    b.axis.stop().unwrap(); let _ = b.update_axis(&cx);'
build
settings micro '' background
cp ../empty "$board"
cat >>"$board" <<'END'
[devices.drive]
driver="auris-motor"
controller="l298n"
bind={in1=18,in2=19,enable=21}
[devices.fan]
driver="auris-motor"
controller="tb6612fng"
bind={in1=22,in2=23,enable=25,standby=26}
[devices.valve]
driver="auris-pump"
controller="solenoid"
bind={output=27}
[devices.axis]
driver="auris-motor"
controller="step-dir"
bind={step=32,direction=33}
END
firmware 'b.drive.stop().unwrap(); b.fan.stop().unwrap(); b.valve.stop().unwrap(); b.axis.stop().unwrap();'
build
cp ../empty "$board"
cat >>"$board" <<'END'
[devices.drive]
driver="auris-motor"
controller="direction-pwm"
bind={direction=18,output=19}
[devices.fan]
driver="auris-motor"
controller="switched"
bind={output=21}
[devices.valve]
driver="auris-pump"
controller="pwm-output"
bind={output=22}
END
firmware 'b.drive.set_speed(0).unwrap();
    b.fan.stop().unwrap(); b.valve.stop().unwrap();
    cx.sleep(Duration::from_millis(25));
    assert_eq!(b.drive.status().unwrap().speed_percent, Some(0));'
build
if "$qemu" --version >/dev/null 2>&1; then
  cp "$CARGO_TARGET_DIR/auris/flash.bin" ../worker.bin
  /usr/bin/python3 -I "$repo/scripts/emulator.py" "$qemu" ../worker.bin "$size" 120 "actuators ready"
fi
cp ../empty "$board"
if [ "$#" = 0 ]; then
  cat >>"$board" <<'END'
[devices.drive]
driver="auris-motor"
controller="lab-switch"
wiring="switched"
bind={output=18}
END
  firmware 'b.drive.stop().unwrap();'
  build
  cp ../empty "$board"
fi
cp ../hello src/main.rs
build
build --locked
echo 'Actuator package tests passed'
