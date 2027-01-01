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
# No key of a person signs this project, and none is made in their folder.
export AURIS_HOME=$work/auris-home

fail() { echo "FAILED: $*"; exit 1; }

# `auris build` has to find the linker itself, so take away what env.sh has set.
plain_path=$(tr : '\n' <<<"$PATH" | grep -v xtensa-esp-elf | paste -sd : -)
if PATH=$plain_path command -v xtensa-esp32-elf-gcc; then fail "the linker is still in PATH"; fi
# In a home folder of its own, so that it does not find the marketplaces of this computer.
auris() {
  env -u LIBCLANG_PATH PATH="${fake:-}$plain_path" HOME="$work/home" \
    CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}" RUSTUP_HOME="${RUSTUP_HOME:-$HOME/.rustup}" \
    "$repo/target/project-tools/debug/auris" "$@"
}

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

# In a folder where nothing else builds. `check.sh` runs other Cargo commands at the same time, and they replace
# the programs in target/host. `auris build` starts itself again by its path, which fails once its file is replaced.
cargo build --locked -p auris-cli -p auris-pack --target-dir target/project-tools
rm -rf "$work" "$result/flash.bin"
mkdir -p "$work/home"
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
# rustup 1.29 writes its settings there whenever it runs, which installs nothing.
left=$(ls -A "$work/rustup")
[ -z "$left" ] || [ "$left" = settings.toml ] || fail "doctor tried to install a toolchain: $left"
sed 's/^auris = { package = "auris-os", path = "/&\/no\/such/' Cargo.toml >"$work/moved.toml"
cp Cargo.toml "$work/Cargo.toml"
cp "$work/moved.toml" Cargo.toml
if out=$(auris doctor 2>&1); then fail "doctor found no problem"; fi
grep -qF "Cargo cannot get Auris: failed to load manifest" <<<"$out" || { echo "$out"; fail "wrong problem"; }
cp "$work/Cargo.toml" Cargo.toml

# The copied Cargo.lock does not name the project yet.
refuses 1 "run \`auris build\` once without --locked" --locked
out=$(auris build)
echo "$out"
command cp -f "$result/report.json" "$work/report.json"
# From a folder inside the project, with nothing but JSON in the output.
(cd src && auris build --locked --json) >"$work/build.json"
/usr/bin/python3 -I - "$work/build.json" "$result/report.json" <<'END'
import json, sys
build, report = (json.load(open(name)) for name in sys.argv[1:])
assert build["ok"] and build["report"] == report
main = report["memory"][0]
# Two of the system, the one for interrupts, and the one of the program.
assert len(report["stacks"]) == 4 and main["stack_bytes"] == 12288, report["stacks"]
assert report["main_stack_bytes"] + main["used_bytes"] == main["size_bytes"]
flash = sum(p["flash_bytes"] for p in report["packages"])
flash += report["unnamed_flash_bytes"] + report["padding_bytes"]
assert flash == build["program_bytes"] == report["budgets"][0]["bytes"]
assert build["program_bytes"] < 50 * 1024 and report["padding_bytes"] < 256, report["budgets"]
END
cmp "$result/report.json" "$work/report.json" || fail "the same program gave another report"
no_paths_in_report() {
  if grep -F -e "$HOME" -e "$repo" "$result/report.json"; then fail "the report has a path of this computer"; fi
}
no_paths_in_report
cargo_esp check --all-targets --locked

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
static LIGHT: fn() -> Option<auris::wiring::Light> = || Some(board::Board::take()?.light);
END
auris build
no_paths "$result/flash.bin"
no_paths "$CARGO_TARGET_DIR/$built/device"
# Cargo notices that only the board file has changed.
cargo_esp check --locked
sed -i.bak 's/light/lamp/' boards/device.toml
refuses 1 "no field \`light\` on type"
# A program cannot drive a pin that belongs to a driver.
echo 'pub fn raw(battery: auris::wiring::VoltageInput) { battery.pin.output(true) }' >>src/main.rs
refuses 1 "field \`pin\` of struct \`VoltageInput\` is private"
sed -i.bak '$d' src/main.rs
sed -i.bak 's/lamp/light/; s/23/34/' boards/device.toml
refuses 1 "boards/device.toml:10: HW-001: output of light has to drive GPIO34"
if out=$(cargo_esp check --locked 2>&1); then fail "Cargo accepted a wrong board"; fi
grep -qF "boards/device.toml:10: HW-001: output of light has to drive GPIO34" <<<"$out" ||
  { echo "$out"; fail "wrong message from Cargo"; }
rm boards/device.toml.bak src/main.rs.bak
cp "$work/board.toml" boards/device.toml
cp "$work/main.rs" src/main.rs

# Every driver, with two devices on one bus, named only through the board module.
cat >>boards/device.toml <<'END'

[buses.i2c0]
type = "i2c"
bind = { sda = 21, scl = 22 }
frequency_hz = 100000
pull_up_ohms = 4700
[devices.level]
driver = "auris-vl53l0x"
bind = { bus = "i2c0" }
address = 0x29
[devices.clock]
driver = "auris-i2c-device"
bind = { bus = "i2c0" }
address = 0x68
[devices.battery]
driver = "auris-adc-voltage"
bind = { input = 34 }
calibration = "boards/calibration.toml"
[devices.pump]
driver = "auris-gpio-led"
bind = { output = 25 }
[devices.start]
driver = "auris-gpio-button"
bind = { input = 32 }
END
cp "$repo/examples/esp32/board-test/boards/calibration.toml" boards
cat >>src/main.rs <<'END'
auris::board!();
#[used]
static MEASURE: fn(&ThreadCx) -> Option<u32> = |cx| {
    use auris::embedded_hal::i2c::I2c;
    let mut board = board::Board::take()?;
    board.clock.bus.in_thread(cx).write(board.clock.address, &[0]).ok()?;
    let event = board.start.next(cx, auris::Deadline::NEVER).ok()?;
    board.pump.set(event == auris::wiring::ButtonEvent::Pressed);
    let distance = board.level.measure(cx).ok()?.value.millimeters;
    Some(board.battery.measure(cx).ok()?.value.millivolts + u32::from(distance))
};
END
auris build
/usr/bin/python3 -I - "$result/report.json" <<'END'
import json, sys
report = json.load(open(sys.argv[1]))
adc = next(c for c in report["optional_code"] if c["name"] == "ADC")
assert adc["compiled"] and adc["asked_by"] == ["the device battery"], adc
files = {p["name"]: p["files"] for p in report["packages"]}["auris-kernel-esp32"]
assert "adc.rs" in files and "i2c.rs" in files, files
drivers = {d["name"] for d in report["drivers"]} - {"auris-i2c-device"}
used = {p["name"] for p in report["packages"] if p["in_image"]}
# The driver of a light is so small that the compiler puts all of it into the code that calls it.
assert len(drivers) == 4 and drivers - {"auris-gpio-led"} <= used, (drivers, used)
END
# Cargo notices that only the calibration has changed.
cargo_esp check --locked
sed -i.bak 's/^measured_mv = 4100/measured_mv = 0/' boards/calibration.toml
if out=$(cargo_esp check --locked 2>&1); then fail "Cargo accepted a wrong calibration"; fi
grep -qF "boards/calibration.toml:8: both voltages have to be higher" <<<"$out" ||
  { echo "$out"; fail "wrong message from Cargo"; }
rm boards/calibration.toml boards/calibration.toml.bak
cp "$work/board.toml" boards/device.toml
cp "$work/main.rs" src/main.rs

# Drivers from packages, named in the board file: a light from this repository and a sensor from outside it.
mkdir -p "$work/lux/src"
cat >"$work/lux/Cargo.toml" <<END
[package]
name = "acme-lux"
version = "1.0.0"
edition = "2024"
[dependencies]
auris-device = { path = "$repo/crates/device" }
embedded-hal-async = "1.0.0"
[package.metadata.auris]
schema = 1
kind = "driver"
adi = 2
device = "Lux"
provides = ["sensor.light.v1"]
stack_bytes = 100
heap = false
[package.metadata.auris.bind.bus]
type = "i2c"
addresses = [0x10, 0x23]
[package.metadata.auris.options.gain]
type = "choice"
values = ["eighth", "double"]
default = "eighth"
END
cat >"$work/lux/src/lib.rs" <<'END'
#![no_std]
use auris_device::{Clock, Error, Quality, Reading, light_sensor::v1::{Illuminance, LightLimits, LightSensor}};
use embedded_hal_async::{delay::DelayNs, i2c::I2c};

pub struct Bind<B> { pub bus: B }
#[derive(Clone, Copy)]
pub enum Gain { Eighth, Double }
pub struct Options { pub address: u8, pub gain: Gain }
pub struct Lux<B, T> { bus: B, clock: T, options: Options }

impl<B: I2c, T: DelayNs + Clock> Lux<B, T> {
    pub fn new(bind: Bind<B>, clock: T, options: Options) -> Self {
        Self { bus: bind.bus, clock, options }
    }
}
impl<B: I2c, T: DelayNs + Clock> LightSensor for Lux<B, T> {
    fn light_limits(&self) -> LightLimits {
        LightLimits::new(Illuminance { millilux: 1 }, Illuminance { millilux: 65535 }, 100)
    }
    async fn measure_light(&mut self) -> Result<Reading<Illuminance>, Error> {
        let mut answer = [0; 2];
        let gain = [self.options.gain as u8];
        self.bus.write_read(self.options.address, &gain, &mut answer).await.map_err(Error::i2c)?;
        self.clock.delay_ms(100).await;
        let value = Illuminance { millilux: u16::from_le_bytes(answer).into() };
        Ok(Reading::new(value, self.clock.now(), Quality::Good))
    }
}
END
cat >>boards/device.toml <<'END'

[buses.i2c0]
type = "i2c"
bind = { sda = 21, scl = 22 }
frequency_hz = 100000
pull_up_ohms = 4700
[devices.lamp]
class = "light.v1"
driver = "auris-pwm-led"
bind = { output = 25 }
frequency_hz = 1000
[devices.room]
class = "sensor.light.v1"
driver = "acme-lux"
bind = { bus = "i2c0" }
address = 0x23
gain = "double"
END
cp boards/device.toml "$work/classes.toml"
cat >>src/main.rs <<'END'
auris::board!();
#[used]
static ROOM: fn(&ThreadCx) -> Option<u32> = |cx| {
    use auris::device::{light::v1::Light, light_sensor::v1::LightSensor, wait};
    let mut board = board::Board::take()?;
    let mut lamp = board.lamp.in_thread(cx);
    let mut room = board.room.in_thread(cx);
    wait(lamp.turn(true)).ok()?;
    Some(wait(room.measure_light()).ok()?.value.millilux)
};
END
# The project does not have them yet. All commands say so, and `auris add` works all the same.
missing="boards/device.toml:15: HW-008: the project has no driver auris-pwm-led. Add it with \`auris add auris-pwm-led\`. It has: auris-gpio-button"
# This stops everything before the build, so the program before it would stay.
rm "$result/flash.bin"
refuses 1 "$missing"
for command in "board check" "inspect pins" "board check boards/device.toml"; do
  # shellcheck disable=SC2086
  if out=$(auris $command 2>&1); then fail "auris $command accepted a missing driver"; fi
  grep -qF "$missing" <<<"$out" || { echo "$out"; fail "auris $command has another message"; }
done
auris add auris-pwm-led --path "$repo/drivers/pwm-led" --no-input
# Under a name of its own in the program.
sed "s|^auris = .*|&\nlux = { package = \"acme-lux\", path = \"$work/lux\" }|" Cargo.toml >"$work/classes-cargo.toml"
cp "$work/classes-cargo.toml" Cargo.toml
# Only a build may change Cargo.lock, so a check before it says what to do.
cp Cargo.lock "$work/before.lock"
if out=$(auris board check 2>&1); then fail "a check without Cargo.lock found the driver"; fi
grep -qF "If nothing has built this project yet, \`auris build\` does what is missing" <<<"$out" ||
  { echo "$out"; fail "wrong message without Cargo.lock"; }
cmp Cargo.lock "$work/before.lock" || fail "a check changed Cargo.lock"
out=$(auris build)
echo "$out"
grep -qF "auris-pwm-led: for lamp" <<<"$out" || fail "the report has no driver for lamp"
no_paths "$result/flash.bin"
no_paths "$CARGO_TARGET_DIR/$built/device"
auris build --locked >/dev/null
cargo_esp check --locked
for command in "board check" "board check boards/device.toml" "inspect pins" "explain room"; do
  # shellcheck disable=SC2086
  auris $command
done
grep -qF "devices   room" <<<"$(auris explain room)" || fail "explain does not name the device of the package"
grep -qF "lamp (output)" <<<"$(auris inspect pins)" || fail "GPIO25 has no user"
# Cargo notices that only the metadata of a driver has changed.
sed -i.bak 's/"eighth", "double"/"eighth", "single"/' "$work/lux/Cargo.toml"
option="boards/device.toml:23: gain of acme-lux has to be: eighth, single; eighth if it is missing"
if out=$(cargo_esp check --locked 2>&1); then fail "Cargo accepted a value that is gone"; fi
grep -qF "$option" <<<"$out" || { echo "$out"; fail "wrong message from Cargo"; }
rm "$result/flash.bin"
refuses 1 "$option"
command mv -f "$work/lux/Cargo.toml.bak" "$work/lux/Cargo.toml"
# Another class, and a driver that does not keep what its Cargo.toml says.
sed 's/class = "light.v1"/class = "light.color.v1"/' "$work/classes.toml" >boards/device.toml
refuses 1 "boards/device.toml:15: lamp has to be light.color.v1, but auris-pwm-led provides only: light.v1, light.dim.v1"
cp "$work/classes.toml" boards/device.toml
sed -i.bak 's/"sensor.light.v1"/&, "sensor.light.continuous.v1"/' "$work/lux/Cargo.toml"
refuses 1 "cannot measure light continuously"
command mv -f "$work/lux/Cargo.toml.bak" "$work/lux/Cargo.toml"
sed 's/"sensor.light.v1"/"sensor.light.continuous.v1"/' "$work/classes.toml" >boards/device.toml
refuses 1 "boards/device.toml:20: room has to be sensor.light.continuous.v1, but acme-lux provides only: sensor.light.v1"
cp "$work/Cargo.toml" Cargo.toml
cp "$repo/Cargo.lock" Cargo.lock
cp "$work/board.toml" boards/device.toml
cp "$work/main.rs" src/main.rs

# An empty package with the name of one from Espressif, so that nothing has to be downloaded.
mkdir -p "$work/esp-hal/src"
printf '[package]\nname = "esp-hal"\nversion = "1.3.0"\nedition = "2024"\n' >"$work/esp-hal/Cargo.toml"
echo '#![no_std]' >"$work/esp-hal/src/lib.rs"
sed "s|^auris = .*|&\nesp-hal = { path = \"$work/esp-hal\" }|" "$work/Cargo.toml" >Cargo.toml
refuses 1 "that are not allowed: esp-hal (used by device)"
# With the radio driver, its closed libraries are allowed, but only the driver may use them.
sed "s|^auris = .*|&\nauris-radio-esp32 = { path = \"$repo/ports/esp32/radio\" }\nauris-chip-esp32 = { path = \"$repo/ports/esp32/chip\" }|" "$work/Cargo.toml" >Cargo.toml
# The program has to start the radio, or the linker would leave the libraries out.
cat >>src/main.rs <<'END'
fn radio(cx: &ThreadCx) {
    // SAFETY: this program never runs.
    let mut flash = unsafe { auris_chip_esp32::flash::RomFlash::new() };
    let started = auris_radio_esp32::Radio::start(cx, &mut flash);
    println!("{:?}", started.map(|(_, calibration)| calibration));
}
END
sed 's/let mut next = /radio(\&cx);\n    &/' src/main.rs >"$work/radio.rs"
cp "$work/radio.rs" src/main.rs
auris build
sed "s|^auris-radio-esp32 = .*|&\nesp-wifi-sys-esp32 = { version = \"0.4\", features = [\"bt\"] }|" Cargo.toml >"$work/radio.toml"
cp "$work/radio.toml" Cargo.toml
refuses 1 "that are not allowed: esp-wifi-sys-esp32 (used by device)"
cp "$work/Cargo.toml" Cargo.toml
cp "$work/main.rs" src/main.rs

# A package says what it supports, and the message names its file and line. It comes through another
# package, and is refused before Cargo compiles anything, so its code may be wrong.
mkdir -p "$work/pressure/src" "$work/sensors/src"
printf '[package]\nname = "sensors"\nversion = "1.0.0"\nedition = "2024"\n[dependencies]\npressure = { path = "../pressure" }\n' >"$work/sensors/Cargo.toml"
echo '#![no_std]' | tee "$work/sensors/src/lib.rs" >"$work/pressure/src/lib.rs"
sed "s|^auris = .*|&\nsensors = { path = \"$work/sensors\" }|" "$work/Cargo.toml" >Cargo.toml
metadata() {
  printf '[package]\nname = "pressure"\nversion = "1.0.0"\nedition = "2024"\n[package.metadata.auris]\nschema = 1\nkind = "driver"\nadi = 1\n%s\nstack_bytes = 200\nheap = false\n[package.metadata.auris.bind.bus]\ntype = "i2c"\n' "$1" >"$work/pressure/Cargo.toml"
}
metadata 'chips = ["esp32"]'
auris build >/dev/null
echo 'compile_error!("too late");' >>"$work/pressure/src/lib.rs"
metadata 'profiles = ["edge"]'
refuses 1 "pressure/Cargo.toml:9: HW-008: the package pressure does not support the profile micro of this project, only: edge"
refuses 1 '"line":9,"code":"HW-008"' --json
metadata 'chip = "esp32"'
refuses 1 "pressure/Cargo.toml:9: unknown setting chip in [package.metadata.auris]"
cp "$work/Cargo.toml" Cargo.toml

# A package from outside this repository with a driver in C, on a real bus.
mkdir -p "$work/sensor"
cp -R "$repo/examples/packages/sht3x/src" "$repo/examples/packages/sht3x/build.rs" "$work/sensor"
rm "$work/sensor/src/tests.rs"
sensor() {
  cat >"$work/sensor/Cargo.toml" <<END
[package]
name = "sensor"
version = "2.0.1"
edition = "2024"
links = "sensor"
[package.metadata.auris]
schema = 1
kind = "driver"
adi = 1
$1
stack_bytes = 176
heap = false
[package.metadata.auris.bind.bus]
type = "i2c"
[dependencies]
embedded-hal = "1"
[build-dependencies]
auris-c = { path = "$repo/tools/c" }
END
}
sensor 'c_code = true'
sed "s|^auris = .*|&\nsensor = { path = \"$work/sensor\" }|" "$work/Cargo.toml" >Cargo.toml
cat >>boards/device.toml <<'END'
[buses.i2c0]
type = "i2c"
bind = { sda = 21, scl = 22 }
frequency_hz = 100000
pull_up_ohms = 4700
[devices.climate]
driver = "auris-i2c-device"
bind = { bus = "i2c0" }
address = 0x44
END
cat >>src/main.rs <<'END'
auris::board!();
struct Sleep<'a>(&'a ThreadCx);
impl auris::embedded_hal::delay::DelayNs for Sleep<'_> {
    fn delay_ns(&mut self, ns: u32) {
        self.0.sleep(auris::Duration::from_micros(u64::from(ns.div_ceil(1000))));
    }
}
#[used]
static CLIMATE: fn(&ThreadCx) -> Option<i32> = |cx| {
    let device = board::Board::take()?.climate;
    let mut sensor = sensor::Sht3x::new(device.bus.in_thread(cx), device.address);
    Some(sensor.measure(&mut Sleep(cx)).ok()?.millicelsius)
};
END
out=$(auris build)
grep -A2 "^C code" <<<"$out" | tee "$work/c.txt"
grep -qx "  sensor" "$work/c.txt" || fail "the report does not name the package with C"
grep -qx "  C code shares the memory of the firmware and can corrupt it" "$work/c.txt" || fail "no warning"
/usr/bin/python3 -I - "$result/report.json" <<'END'
import json, sys
packages = {p["name"]: p for p in json.load(open(sys.argv[1]))["packages"]}
assert [name for name, p in packages.items() if p["c_code"]] == ["sensor"], packages
# The C code counts for its package, with its file.
assert packages["sensor"]["in_image"], packages["sensor"]
assert packages["sensor"]["files"] == ["lib.rs", "sht3x.c"], packages["sensor"]
END
no_paths "$result/flash.bin"
no_paths "$CARGO_TARGET_DIR/$built/device"
no_paths_in_report
# Nothing of the C library, neither its headers nor its functions.
cp "$work/sensor/src/sht3x.c" "$work/sht3x.c"
echo '#include <stdio.h>' >>"$work/sensor/src/sht3x.c"
refuses 1 "sensor does not compile"
refuses 1 "stdio.h: No such file or directory"
cp "$work/sht3x.c" "$work/sensor/src/sht3x.c"
sed -i.bak 's|^    if (port == NULL|    extern int rand(void); address += (uint8_t)rand();\n&|' "$work/sensor/src/sht3x.c"
refuses 1 "undefined reference to \`rand'"
rm "$work/sensor/src/sht3x.c.bak"
cp "$work/sht3x.c" "$work/sensor/src/sht3x.c"
# What Auris would not start: a variable for each thread, and a function that runs before main.
sed 's|^    if (port == NULL|    static _Thread_local volatile uint32_t last = 7; port_size += last - 7;\n&|' "$work/sht3x.c" >"$work/sensor/src/sht3x.c"
refuses 1 "a variable for each thread, such as _Thread_local in C, does not work in Auris"
{ cat "$work/sht3x.c"; echo '__attribute__((constructor)) static void early(void) { __asm__ volatile("nop"); }'; } >"$work/sensor/src/sht3x.c"
refuses 1 "a function that runs before main, such as a constructor in C, does not work in Auris"
# A header outside src, where a change would not compile the C code again.
echo '#define LIMIT 5' >"$work/sensor/limit.h"
{ cat "$work/sht3x.c"; echo '#include "../limit.h"'; } >"$work/sensor/src/sht3x.c"
refuses 1 "the C code of the package sensor reads src/../limit.h, which is outside its folder src"
rm "$work/sensor/limit.h"
cp "$work/sht3x.c" "$work/sensor/src/sht3x.c"
# Two packages, each with a helper of the same name in a C file of its own. The linker must not give
# one package the helper of the other.
for name in one two; do
  mkdir -p "$work/$name/src"
  printf '[package]\nname = "%s"\nversion = "1.0.0"\nedition = "2024"\n[build-dependencies]\nauris-c = { path = "%s/tools/c" }\n' $name "$repo" >"$work/$name/Cargo.toml"
  echo 'fn main() { auris_c::compile(&["src/main.c", "src/help.c"], &[]); }' >"$work/$name/build.rs"
  echo "int help(void); int $name(void) { return help(); }" >"$work/$name/src/main.c"
  echo "int help(void) { return sizeof(\"$name\"); }" >"$work/$name/src/help.c"
  printf '#![no_std]\nunsafe extern "C" { safe fn %s() -> i32; }\npub fn go() -> i32 { %s() }\n' $name $name >"$work/$name/src/lib.rs"
done
cp Cargo.toml "$work/with_sensor.toml"
cp src/main.rs "$work/with_sensor.rs"
sed "s|^auris = .*|&\none = { path = \"$work/one\" }\ntwo = { path = \"$work/two\" }|" "$work/with_sensor.toml" >Cargo.toml
echo '#[used] static BOTH: fn() -> i32 = || one::go() + two::go();' >>src/main.rs
refuses 1 "multiple definition of \`help'"
# As it has to be: static, or with the name of the package.
sed -i.bak 's/help(void)/two_help(void)/; s/return help()/return two_help()/' "$work"/two/src/*.c
rm "$work"/two/src/*.bak
auris build >/dev/null
cp "$work/with_sensor.toml" Cargo.toml
cp "$work/with_sensor.rs" src/main.rs
# A package that hides its C code.
sensor ''
refuses 1 "sensor/Cargo.toml:6: the package sensor contains C code or a finished library, but does not say so. Write c_code = true"
sensor 'c_code = true'
# A toolchain that links, but has no C compiler. Nothing is compiled then.
mkdir -p "$work/bin" "$work/sysroot/xtensa-esp-elf/bin"
cat >"$work/bin/rustup" <<END
#!/bin/bash
[ "\$*" != "run $ESP rustc --print=sysroot" ] || { echo "$work/sysroot"; exit; }
exec "$(PATH=$plain_path command -v rustup)" "\$@"
END
cat >"$work/sysroot/xtensa-esp-elf/bin/xtensa-esp32-elf-gcc" <<END
#!/bin/bash
[ "\$1" != -print-prog-name=cc1 ] || { echo cc1; exit; }
exec "$(command -v xtensa-esp32-elf-gcc)" "\$@"
END
chmod +x "$work/bin/rustup" "$work/sysroot/xtensa-esp-elf/bin/xtensa-esp32-elf-gcc"
fake=$work/bin: refuses 1 "the program uses C code, in sensor, but the C compiler is missing: xtensa-esp32-elf-gcc has no cc1. Run \`auris setup\`"
rm -r "$work/bin"
cp "$work/board.toml" boards/device.toml
cp "$work/Cargo.toml" Cargo.toml
cp "$work/main.rs" src/main.rs

echo 'fn wrong() -> u32 { "text" }' >>src/main.rs
refuses 1 "error[E0308]: mismatched types"
cp "$work/main.rs" src/main.rs

# Fills the program up to the limit of the profile, builds it, and prints the numbers for `fill`.
full_program() {
  fill 16 16 16 16 16 16
  auris build >&2
  /usr/bin/python3 -I - "$result/report.json" <<'END'
import json, sys
budget = json.load(open(sys.argv[1]))["budgets"][0]
left = budget["limit_bytes"] - budget["bytes"]
# Most of it as constants, because code reaches only 256 KiB far for its own.
print(16 + left // 65536 * 65536, 16 + left % 65536, 16, 16, 16, 16)
END
}

# Every budget, full and then a little over. In bytes: constants, data between the code,
# main data RAM, upper data RAM, instruction RAM, RTC memory.
fill() {
  cp "$work/main.rs" src/main.rs
  local section i=0
  for section in .rodata.fill .text.fill .bss.fill .upper.fill .rwtext.fill .rtc_slow.fill; do
    i=$((i + 1))
    cat >>src/main.rs <<END
#[used]
#[unsafe(link_section = "$section")]
static FILL_$i: [u32; $1 / 4] = [$([ $i -gt 2 ] && echo 0 || echo 7); $1 / 4];
END
    shift
  done
}
fill 16 16 16 16 16 16
auris build >/dev/null
full=$(/usr/bin/python3 -I - "$result/report.json" <<'END'
import json, sys
left = [b["limit_bytes"] - b["bytes"] for b in json.load(open(sys.argv[1]))["budgets"]]
program, _, main, upper, code, rtc = left
# Full instruction RAM is in the program too, so measure again then.
# Main data RAM fills up in steps of 64 bytes, because one variable starts on such an address.
print(16, 16, *(16 + n for n in (main // 64 * 64, upper, code, rtc)))
END
)
fill $full
auris build >/dev/null
full=$(/usr/bin/python3 -I - "$result/report.json" $full <<'END'
import json, sys
budgets = json.load(open(sys.argv[1]))["budgets"]
left = [b["limit_bytes"] - b["bytes"] for b in budgets]
# Most of it as constants, because code reaches only 256 KiB far for its own.
print(16 + left[0] // 65536 * 65536, 16 + left[0] % 65536, *sys.argv[4:])
END
)
echo "full: $full"
fill $full
auris build
main_left=$(/usr/bin/python3 -I - "$result/report.json" <<'END'
import json, sys
for budget in json.load(open(sys.argv[1]))["budgets"]:
    left = budget["limit_bytes"] - budget["bytes"]
    most = {"bootloader": 49152, "main data RAM": 63}.get(budget["name"], 0)
    assert budget["ok"] and 0 <= left <= most, budget
    if budget["name"] == "main data RAM":
        print(left)
END
)
# Constants that end around the start of a flash page. The code has to follow them directly: there
# must be no filler of up to 64 KiB, which espflash adds if an address does not fit.
fill 16 16 16 16 16 16
auris build >/dev/null
to_page=$(/usr/bin/python3 -I - "$result/app.bin" <<'END'
import struct, sys
address, length = struct.unpack_from("<II", open(sys.argv[1], "rb").read(), 24)
assert address == 0x3F400020
print(16 + 0x10000 - 0x20 - length)
END
)
for past in -12 -8 -4 0 4 32 36 40; do
  fill $((to_page + past)) 16 16 16 16 16
  auris build >/dev/null
  /usr/bin/python3 -I - "$result/app.bin" "$past" <<'END'
import struct, sys
app, past, at, parts = open(sys.argv[1], "rb").read(), int(sys.argv[2]), 24, []
for _ in range(app[1]):
    address, length = struct.unpack_from("<II", app, at)
    parts.append((address, at + 8, at + 8 + length))
    at += 8 + length
(_, _, constants_end), (code, code_at, _) = parts[:2]
# espflash wants at least 36 bytes in the last page.
assert constants_end == 0x10000 + (past if past < 0 else max(past, 36)), hex(constants_end)
assert code >> 16 == 0x400D and code % 65536 == code_at % 65536 and code_at == constants_end + 8
assert all(address for address, _, _ in parts), parts
END
done
# A constant with a large alignment must not move the others away from the headers. That could bring
# up to 64 KiB of filler back, depending on the parts in RAM.
cat "$work/main.rs" - >src/main.rs <<'END'
#[repr(align(64))]
struct Wide([u32; 16]);
#[used]
static WIDE: Wide = Wide([7; 16]);
END
auris build >/dev/null
/usr/bin/python3 -I - "$result/app.bin" <<'END'
import struct, sys
app = open(sys.argv[1], "rb").read()
constants, length = struct.unpack_from("<II", app, 24)
code, = struct.unpack_from("<I", app, 32 + length)
assert constants == 0x3F400020 and code == 0x400D0000 + 40 + length, (hex(constants), hex(code))
END
read -r constants code main upper iram rtc <<<"$full"
fill "$constants" $((code + 16)) "$main" "$upper" "$iram" "$rtc"
refuses 4 "the program is 705 KiB, but the limit is 704 KiB. Make it 16 bytes smaller"
# What takes the memory can still be seen, with the reason.
out=$(auris inspect memory 2>&1) || fail "inspect memory needs a program that fits"
grep -qF "refuses this program: the program is 705 KiB" <<<"$out" || { echo "$out"; fail "no reason"; }
grep -qF "main stack, which gets the rest" <<<"$out" || { echo "$out"; fail "no stacks"; }
/usr/bin/python3 -I - "$result/report.json" <<'END'
import json, sys
over = [b["name"] for b in json.load(open(sys.argv[1]))["budgets"] if not b["ok"]]
assert over == ["program"], over
END
fill 16 16 16 $((upper + 4)) $((iram + 4)) $((rtc + 4))
for text in "upper data RAM is 4 bytes" "instruction RAM is 4 bytes" "RTC memory is 4 bytes"; do
  refuses 4 "$text over its limit"
done
fill 16 16 $((main + 64)) 16 16 16
refuses 4 "main data RAM has less than 8 KiB left for the main stack"
fill 16 16 $((main + 8192 + 64)) 16 16 16
refuses 4 "main data RAM is $((64 - main_left)) bytes over its limit"
cp "$work/main.rs" src/main.rs

# A project with a library of its own. It is one package in the report, not two.
echo 'pub fn seven() -> u32 { core::hint::black_box(7) }' | cat <(echo '#![no_std]') - >src/lib.rs
printf '\n[lib]\nname = "logic"\n' >>Cargo.toml
echo '#[used] static SEVEN: fn() -> u32 = logic::seven;' >>src/main.rs
auris build >/dev/null
/usr/bin/python3 -I - "$result/report.json" <<'END'
import json, sys
found = [p for p in json.load(open(sys.argv[1]))["packages"] if p["name"] in ("device", "logic")]
assert len(found) == 1 and found[0]["files"] == ["lib.rs", "main.rs"], found
assert found[0]["data_ram_bytes"] >= 4096, found
END
rm src/lib.rs
cp "$work/Cargo.toml" Cargo.toml
cp "$work/main.rs" src/main.rs

# The test bench, with its real board file. All of it fits with a lot to spare for the radio.
cp "$repo"/examples/esp32/bench/src/*.rs src
cp "$repo/examples/esp32/bench/boards/bench.toml" boards/device.toml
auris build
/usr/bin/python3 -I - "$result/report.json" <<'END'
import json, sys
report = json.load(open(sys.argv[1]))
devices = sorted(d for driver in report["drivers"] for d in driver["devices"])
assert devices == ["action_button", "battery", "liquid_sensor", "power_button", "pump",
                   "status_led", "valve"], devices
asked = [c["name"] for c in report["optional_code"] if c["compiled"]]
assert asked == ["ADC"], asked
END
# The commands that show parts of this report. They say the same as the build, and keep its result.
auris inspect memory
auris inspect memory --json >"$work/memory.json"
auris explain battery
auris explain battery --json >"$work/battery.json"
auris explain auris_kernel --json >"$work/kernel.json"
[ -e "$result/flash.bin" ] || fail "inspect or explain removed flash.bin"
/usr/bin/python3 -I - "$result/report.json" "$work"/{memory,battery,kernel}.json <<'END'
import json, sys
report, memory, battery, kernel = (json.load(open(name)) for name in sys.argv[1:])
assert memory["ok"] and memory["name"] == "device" and memory["build_refused"] is None
for field in ("memory", "main_stack_bytes", "stacks", "largest_in_memory", "packages"):
    assert memory[field] == report[field], field
# The name of a device, and also of optional code that is not there.
code, device, driver = battery["found"]
assert (code["kind"], code["compiled"]) == ("optional_code", False), code
assert (device["driver"], device["place"]) == ("auris-adc-voltage", "GPIO34"), device
assert driver["devices"] == ["battery"] and driver["in_image"], driver
[kernel] = kernel["found"]
assert kernel["path"] == ["device", "auris-os", "auris-kernel"], kernel
same = next(p for p in report["packages"] if p["name"] == "auris-kernel")
assert same.items() <= kernel.items(), kernel
END
if out=$(auris explain auris-kernl 2>&1); then fail "it explained an unknown name"; fi
grep -qF "Did you mean auris-kernel?" <<<"$out" || { echo "$out"; fail "no hint"; }
rm src/states.rs
cp "$work/board.toml" boards/device.toml
cp "$work/main.rs" src/main.rs

# A program with nothing but buttons. First, everything in it has to be known here, so that new
# code of Auris in every program has to be added on purpose.
cp "$repo/examples/esp32/buttons/src/main.rs" src/main.rs
cp "$repo/examples/esp32/buttons/boards/buttons.toml" boards/device.toml
auris build
no_paths_in_report
/usr/bin/python3 -I "$repo/scripts/buttons_only.py" "$result/report.json"

# The power service, with one program on a battery and on mains. Prints what each report holds.
command cp -f "$result/flash.bin" "$work/buttons.bin"
cp auris.toml "$work/auris.toml"
service() { cat "$work/auris.toml" <(printf '\n[services.power]\n%s\n' "$1") >auris.toml; }
on_battery='source = "battery"
monitor = "battery"
low_mv = 3500
enough_mv = 3700'
power_report() {
  /usr/bin/python3 -I - "$result/report.json" "$@" <<'END'
import json, sys
report, battery = json.load(open(sys.argv[1])), sys.argv[2] == "battery"
code = {c["name"]: c for c in report["optional_code"]}
in_image = {p["name"] for p in report["packages"] if p["in_image"]}
files = [f"{p['name']}/{f}" for p in report["packages"] for f in p["files"]]
print(sys.argv[2], "holds", code["battery"]["found"] + code["ADC"]["found"], "in", report["budgets"][0]["bytes"], "bytes")
assert code["battery"]["asked_by"] == (["the service power"] if battery else []), code
assert code["battery"]["compiled"] == code["ADC"]["compiled"] == battery, code
for name in ("auris-power", "auris-adc-voltage"):
    assert (name in in_image) == battery, (name, in_image)
assert not code["radio"]["compiled"] and not code["update"]["compiled"], code
END
}
# The program in docs/power.md, on mains. Its board has no ADC, so the build refuses code for that.
{
  echo '#![no_std]
#![no_main]
use auris::{Duration, Priority, Stack, Thread, ThreadCx, println};
static STACK: Stack<4096> = Stack::new();
static WATCH: Thread = Thread::new("watch", Priority::new(5), &STACK, watch);
auris::app!(WATCH);'
  sed -n '/^```rust$/,/^```$/p' "$repo/docs/power.md" | sed '/^```/d'
} >src/main.rs
service 'source = "mains"'
auris build >/dev/null
power_report mains
cp "$repo/examples/esp32/power/src/main.rs" src/main.rs
sed "s/^board = .*/board = \"boards\/device.toml\"/" "$repo/examples/esp32/power/auris.toml" >auris.toml
cp "$repo/examples/esp32/power/boards/power.toml" boards/device.toml
auris build
power_report battery
service 'source = "mains"'
auris build
# The board still has the device that measures, and nothing uses it.
/usr/bin/python3 -I - "$result/report.json" <<'END'
import json, sys
report = json.load(open(sys.argv[1]))
assert [d["devices"] for d in report["drivers"]] == [["battery"]], report["drivers"]
END
power_report mains
# Without that device, nothing asks for the ADC, so the build itself would refuse its code.
sed -i.bak '/^\[devices.battery\]/,$d' boards/device.toml
auris build >/dev/null
power_report mains
# Off, the program that needs the service does not compile.
cp "$work/auris.toml" auris.toml
refuses 1 "no field \`power\` on type"
service "$on_battery"
refuses 1 "auris.toml:9: monitor has to be the name of a device in the board file"
service 'source = "usb"'
refuses 1 "auris.toml:8: the source usb is planned and does not work yet"
# The buttons again, with the service and then without it. That leaves no trace.
cat "$repo/examples/esp32/buttons/boards/buttons.toml" \
  <(sed -n '/^\[devices.battery\]/,$p' "$repo/examples/esp32/power/boards/power.toml") >boards/device.toml
sed 's/^    let mut buttons = .*/    let mut power = board.power;\n&/
  s/^        cx.sleep.*/        if power.measure(\&cx).is_enough() { println!("enough"); }\n&/' \
  "$repo/examples/esp32/buttons/src/main.rs" >src/main.rs
service "$on_battery"
auris build >/dev/null
power_report battery
if /usr/bin/python3 -I "$repo/scripts/buttons_only.py" "$result/report.json"; then
  fail "the list of known code let the power service in"
fi
cp "$work/auris.toml" auris.toml
cp "$repo/examples/esp32/buttons/src/main.rs" src/main.rs
cp "$repo/examples/esp32/buttons/boards/buttons.toml" boards/device.toml
auris build >/dev/null
/usr/bin/python3 -I "$repo/scripts/buttons_only.py" "$result/report.json"
cmp "$result/flash.bin" "$work/buttons.bin" || fail "the power service left something behind"
rm boards/device.toml.bak

# Deep sleep, with the program of the page about it.
sleeps() { cat "$work/auris.toml" <(printf '\n[services.sleep]\n%s\n' "$1") >auris.toml; }
printf '#![no_std]\n#![no_main]\n' >src/main.rs
awk '/^```rust$/ { inside = !done; next } /^```$/ { done = done || inside; inside = 0 } inside' \
  "$repo/apps/docs/content/docs/sdk/sleep.md" >>src/main.rs
sleeps 'mode = "deep"
wake_every = "15min"'
auris build
# Two copies of a number with 4 bytes, and 16 bytes more in each.
/usr/bin/python3 -I - "$result/report.json" <<'END'
import json, sys
budgets = {b["name"]: b for b in json.load(open(sys.argv[1]))["budgets"]}
kept = budgets["data kept in sleep"]
assert (kept["bytes"], kept["limit_bytes"], kept["ok"]) == (40, 4096, True), kept
END
sed -i.bak 's/^static COUNT.*/&\n#[auris::kept]\nstatic TOO_MUCH: Kept<[u32; 505]> = Kept::new();/
  s/^    COUNT.set.*/&\n    TOO_MUCH.set(\&cx, \&[count; 505]);/' src/main.rs
refuses 4 "data kept in sleep takes more than 4096 bytes"
sleeps 'mode = "deep"'
refuses 1 "auris.toml:7: nothing wakes this device: add wake_every, or wake = true to a button in boards/device.toml"
sleeps 'mode = "light"
wake_every = "15min"'
refuses 1 "auris.toml:9: wake_every needs after in the mode light"
sleeps 'mode = "deep"'
sed -i.bak 's/^pull = "up"/&\nwake = true/; s/input = 33/input = 23/' boards/device.toml
refuses 1 "stop cannot wake the chip from deep sleep on pin 23. Use one of 4, 13, 14, 25 to 27, 32 to 36 or 39"
# Light sleep, with the program of its page. The button needs nothing in the board file, on any pin.
cp "$repo/examples/esp32/buttons/boards/buttons.toml" boards/device.toml
sed -i.bak 's/input = 32/input = 23/' boards/device.toml
cp src/main.rs "$work/deep.rs"
printf '#![no_std]\n#![no_main]\n' >src/main.rs
awk '/^```rust$/ { inside = !done; next } /^```$/ { done = done || inside; inside = 0 } inside' \
  "$repo/apps/docs/content/docs/sdk/light-sleep.md" >>src/main.rs
sleeps 'mode = "light"'
auris build
cp "$work/deep.rs" src/main.rs
# Off, a program that sleeps does not compile, and the buttons have no trace of it.
cp "$work/auris.toml" auris.toml
cp "$repo/examples/esp32/buttons/boards/buttons.toml" boards/device.toml
mv src/main.rs.bak src/main.rs
refuses 1 "sleep"
cp "$repo/examples/esp32/buttons/src/main.rs" src/main.rs
auris build >/dev/null
/usr/bin/python3 -I "$repo/scripts/buttons_only.py" "$result/report.json"
cmp "$result/flash.bin" "$work/buttons.bin" || fail "deep sleep left something behind"
rm boards/device.toml.bak

# The time of day, with the program of its page.
with_zone() { cat "$work/auris.toml" <(printf '\n[services.clock]\n%s\n' "$1") >auris.toml; }
printf '#![no_std]\n#![no_main]\n' >src/main.rs
awk '/^```rust$/ { inside = !done; next } /^```$/ { done = done || inside; inside = 0 } inside' \
  "$repo/apps/docs/content/docs/sdk/clock.md" >>src/main.rs
with_zone 'time_zone = "CET-1CEST,M3.5.0,M10.5.0/3"'
auris build
LC_ALL=C grep -qF $'\x01AurisClock\x01' "$result/flash.bin" || fail "the program does not have the mark of the clock"
# Off, such a program does not compile, and the buttons have no trace of it.
cp "$work/auris.toml" auris.toml
refuses 1 "clock"
with_zone 'time_zone = "Europe/Berlin"'
refuses 1 "auris time zone Europe/Berlin"
cp "$work/auris.toml" auris.toml
cp "$repo/examples/esp32/buttons/src/main.rs" src/main.rs
auris build >/dev/null
/usr/bin/python3 -I "$repo/scripts/buttons_only.py" "$result/report.json"
cmp "$result/flash.bin" "$work/buttons.bin" || fail "the clock left something behind"

# Sleep by itself: the four examples, as projects. `auris build` alone turns on what each of them needs.
sleeper() {
  cp "$repo/examples/esp32/$1/src/main.rs" src/main.rs
  sed 's/^board = .*/board = "boards\/device.toml"/' "$repo/examples/esp32/$1/auris.toml" >auris.toml
  cp "$repo/examples/esp32/$1/boards/"*.toml boards/device.toml
}
for name in sleep-every sleep-after stay-awake sleep-night; do
  sleeper $name
  auris build >/dev/null
  # The thread for it has a stack of its own. A program that calls `sleep::now` needs none.
  found=yes
  grep -qF '"auris_start_esp32::itself::start::THREAD"' "$result/report.json" || found=no
  expected=yes
  [ $name != sleep-every ] || expected=no
  [ $found = $expected ] || fail "$name: is the thread for sleep there? $found, instead of $expected"
done
# What only the finished program shows, and only with the right names of functions in it.
warns() {
  local out
  out=$(auris build "${@:2}" 2>&1) || { echo "$out"; fail "the build failed"; }
  if [ -n "$1" ]; then
    grep -qF -- "warning: $1" <<<"$out" || { echo "$out"; fail "no warning: $1"; }
  elif grep "^warning: auris.toml" <<<"$out"; then
    fail "a warning too many"
  fi
}
warns ""
sleeper sleep-every
warns ""
sed -i.bak 's/sleep::now(&cx)/Err::<core::convert::Infallible, _>(0)/' src/main.rs
warns 'auris.toml: this device never sleeps. With mode = "deep"'
warns '' --json | grep -q . && fail "a warning in JSON is printed too"
auris build --json 2>/dev/null | grep -qF '"line":null,"code":null,"text":"this device never sleeps' ||
  fail "the warning is not in the JSON"
rm src/main.rs.bak
# The program of sleep-after with the settings of sleep-night: nothing sets its clock.
sleeper sleep-night
cp "$repo/examples/esp32/sleep-after/src/main.rs" src/main.rs
warns "auris.toml: this device never knows the time, so it never wakes, goes off or comes on at a time of day"
sleeper sleep-night
sed -i.bak '/^on_at/d' auris.toml
# Wrong settings stop everything before the build, so the last program would stay.
rm -f "$result/flash.bin"
refuses 1 "off_at needs on_at, or the device never comes back by itself"
sleeper sleep-night
sed -i.bak '/^time_zone/d' auris.toml
refuses 1 "off_at needs a time zone. Add time_zone to [services.clock], or \"UTC0\""
rm auris.toml.bak
cp "$work/auris.toml" auris.toml
cp "$repo/examples/esp32/buttons/boards/buttons.toml" boards/device.toml
cp "$repo/examples/esp32/buttons/src/main.rs" src/main.rs
auris build >/dev/null
/usr/bin/python3 -I "$repo/scripts/buttons_only.py" "$result/report.json"
cmp "$result/flash.bin" "$work/buttons.bin" || fail "sleep by itself left something behind"

# Then such code gets in through another package.
mkdir -p "$work/helper/src"
printf '[package]\nname = "helper"\nversion = "1.0.0"\nedition = "2024"\n[dependencies]\n' >"$work/helper/Cargo.toml"
printf '#![no_std]\npub fn help() {\n' >"$work/helper/src/lib.rs"
for name in trouble-host fast-adc1 auris-update battery-gauge; do
  mkdir -p "$work/$name/src"
  printf '[package]\nname = "%s"\nversion = "1.0.0"\nedition = "2024"\n' $name >"$work/$name/Cargo.toml"
  printf '#![no_std]\n#[inline(never)]\npub fn go() { core::hint::black_box(1); }\n' >"$work/$name/src/lib.rs"
  echo "$name = { path = \"../$name\" }" >>"$work/helper/Cargo.toml"
  echo "${name/-/_}::go();" >>"$work/helper/src/lib.rs"
done
echo '}' >>"$work/helper/src/lib.rs"
sed "s|^auris = .*|&\nhelper = { path = \"$work/helper\" }|" "$work/Cargo.toml" >Cargo.toml
sed -i.bak 's/^    println!("buttons ready");/    helper::help();\n&/' src/main.rs
refuses 1 "radio code (trouble-host), ADC code (fast-adc1), update code (auris-update), battery code (battery-gauge)"
if /usr/bin/python3 -I "$repo/scripts/buttons_only.py" "$result/report.json"; then
  fail "the list of known code let something else in"
fi
# Even then, it can be explained who brings it.
out=$(auris explain trouble-host 2>&1) || fail "a refused program cannot be explained"
grep -qF "why       device -> helper -> trouble-host" <<<"$out" || { echo "$out"; fail "wrong reason"; }
# On mains, the power service does not ask for battery code either.
cp auris.toml "$work/auris.toml"
service 'source = "mains"'
refuses 1 "battery code (battery-gauge)"
cp "$work/auris.toml" auris.toml
# The project may ask for one of them, and then only the others are refused.
echo "fast-adc1 = { path = \"$work/fast-adc1\" }" >"$work/line"
sed -i.bak "/^helper = /r $work/line" Cargo.toml
refuses 1 "asks for: radio code (trouble-host), update code (auris-update), battery code (battery-gauge)."
rm src/main.rs.bak Cargo.toml.bak
cp "$work/Cargo.toml" Cargo.toml
cp "$work/board.toml" boards/device.toml
cp "$work/main.rs" src/main.rs

# The decorators add nothing: a program with them is the same to the byte as one with their code written
# by hand.
for way in by_hand decorators; do
  cp "$repo/crates/auris/tests/same_bytes/$way.rs" src/main.rs
  auris build >/dev/null
  cp "$CARGO_TARGET_DIR/$built/device" "$work/$way.elf"
done
/usr/bin/python3 -I "$repo/scripts/same_bytes.py" "$work/by_hand.elf" "$work/decorators.elf"
cp "$work/main.rs" src/main.rs

# Async tasks need the feature `async`, and no package beside `auris`. The first build has dropped what
# they need from the project's Cargo.lock, so it starts from that of Auris again.
cp Cargo.lock "$work/Cargo.lock"
cp "$repo/Cargo.lock" Cargo.lock
sed 's/"esp32"/"esp32", "async"/' "$work/Cargo.toml" >Cargo.toml
cat >src/main.rs <<'END'
#![no_std]
#![no_main]
#![forbid(unsafe_code)]

use auris::{Spawner, embassy_time::Timer, println};

#[auris::main(priority = 10, stack = 20480)]
async fn main(spawner: Spawner) {
    spawner.spawn(blink().unwrap());
}

#[auris::task]
async fn blink() {
    loop {
        Timer::after_millis(500).await;
        println!("half a second");
    }
}
END
CARGO_NET_OFFLINE=true auris build
no_paths_in_report
/usr/bin/python3 -I - "$result/report.json" <<'END'
import json, sys
report = json.load(open(sys.argv[1]))
used = {p["name"] for p in report["packages"] if p["in_image"]}
assert {"auris-async", "embassy-executor"} <= used, used
assert report["budgets"][0]["bytes"] < 50 * 1024, report["budgets"]
END
# A Bluetooth device needs only the feature `bluetooth`, and nothing in the build script.
sed 's/"esp32"/"esp32", "bluetooth"/' "$work/Cargo.toml" >Cargo.toml
cat >src/main.rs <<'END'
#![no_std]
#![no_main]
#![forbid(unsafe_code)]

use auris::{
    ThreadCx,
    bluetooth::{self, Bluetooth, Device, Event},
};

#[bluetooth::device(name = "Auris lamp")]
struct Lamp {
    light: Light,
}

#[bluetooth::service(uuid = "6b2f0010-7f0a-4c39-9d3c-1f6a3d1c5e20")]
struct Light {
    #[value(uuid = "6b2f0011-7f0a-4c39-9d3c-1f6a3d1c5e20", read, write)]
    on: bool,
}

#[auris::main(priority = 10, stack = 20480)]
fn main(cx: ThreadCx) -> ! {
    // This blocks, so it cannot be in an async task.
    let bluetooth = bluetooth::start(&cx).expect("the radio starts");
    auris::run_tasks(&cx, |spawner| spawner.spawn(lamp(bluetooth).unwrap()))
}

#[auris::task]
async fn lamp(bluetooth: Bluetooth) {
    let ended = Lamp::run(bluetooth, serve).await;
    panic!("Bluetooth has stopped: {ended:?}");
}

async fn serve(lamp: &Device<'_, Lamp>) -> bluetooth::Error {
    loop {
        let phone = match lamp.advertise().await {
            Ok(phone) => phone,
            Err(error) => return error,
        };
        loop {
            match phone.next().await {
                Event::Write(write) => {
                    if let Some(on) = write.get(&lamp.light.on) {
                        auris::println!("light {on}");
                    }
                    write.accept().await;
                }
                Event::Disconnected(_) => break,
                _ => {}
            }
        }
    }
}
END
CARGO_NET_OFFLINE=true auris build
no_paths_in_report
/usr/bin/python3 -I - "$result/report.json" <<'END'
import json, sys
report = json.load(open(sys.argv[1]))
used = {p["name"] for p in report["packages"] if p["in_image"]}
assert {"auris-bluetooth", "auris-bluetooth-device", "auris-radio-esp32", "trouble-host"} <= used, used
radio = next(c for c in report["optional_code"] if c["name"] == "radio")
assert radio["compiled"] and radio["asked_by"] == ["the feature bluetooth of auris in Cargo.toml"], radio
budgets = {b["name"]: b for b in report["budgets"]}
assert all(b["ok"] for b in budgets.values()), budgets
# The heap of the radio.
assert budgets["upper data RAM"]["bytes"] >= 48 * 1024, budgets
END
# This is the program in the documentation. It has to be able to pair, too.
/usr/bin/python3 -I "$repo/scripts/bluetooth_stack.py" "$CARGO_TARGET_DIR/$built/device"
cp "$work/Cargo.lock" Cargo.lock
cp "$work/Cargo.toml" Cargo.toml
cp "$work/main.rs" src/main.rs

# An espflash that makes random data. As much as a bootloader may have, and more than the program.
mkdir "$work/bin"
printf '#!/bin/bash\n[ "$1" != --version ] || { echo "espflash 4.7.0"; exit; }\nhead -c 49152 /dev/urandom >"${@: -1}"\n' >"$work/bin/espflash"
chmod +x "$work/bin/espflash"
fake=$work/bin: refuses 1 "is not a program that the ESP32 bootloader can load"

# `auris flash` on a stand-in for the board: a file with the 4 MB of flash, full of old data.
cat >"$work/bin/espflash" <<END
#!/bin/bash
if [ "\$1" = read-flash ]; then
  exec dd if="$work/board" of="\${@: -1}" bs=4096 skip=\$((\${@: -3:1} / 4096)) count=\$((\${@: -2:1} / 4096)) 2>/dev/null
fi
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

# Signed start: on, kept without the option, off, and as before without the key.
auris build >/dev/null
command cp -f "$result/flash.bin" "$work/unsigned.bin"
board_starts() { "$repo/target/project-tools/debug/auris-pack" check micro "$work/board" >"$work/start"; }
if fake=$work/bin: auris flash --signed-start on --port "$work/port" 2>"$work/other"; then fail "it needs a key"; fi
grep -qF "\`auris start-key\` makes one" "$work/other" || { cat "$work/other"; fail "no reason"; }
auris start-key >"$work/key-text"
start_key=$(sed -n 's/^\( *[^ ]* \)\{0,1\}Made start key \([0-9a-f]*\) .*/\2/p' "$work/key-text")
[ "${#start_key}" -eq 8 ] || { cat "$work/key-text"; fail "no key"; }
for option in "--signed-start on" ""; do
  fake=$work/bin: auris flash $option --port "$work/port"
  { board_starts && grep -qF "slot A" "$work/start"; } || fail "the signed program does not start"
  LC_ALL=C grep -qaF startkey "$result/bootloader.bin" || fail "signed start is not on after: $option"
done
command cp -f "$work/board" "$work/kept"
# A development build has an open shell, and is never signed for the start. A release has none, whichever command
# makes it. Without the shell, nothing speaks of it.
says_open="  shell       open to whoever has the cable"
says_signed="  shell       only for the owner of a key"
warns="warning: this program is not signed for the start, because it has a shell"
auris build >"$work/text" 2>"$work/other"
if grep -qF -e "$says_open" -e "$warns" "$work/text" "$work/other"; then fail "it names a shell that is not there"; fi
cp Cargo.lock "$work/Cargo.lock"
cp "$repo/Cargo.lock" Cargo.lock
sed 's/"esp32"/"esp32", "shell"/' "$work/Cargo.toml" >Cargo.toml
# The whole program that the page about the shell shows.
page=$repo/apps/docs/content/docs/sdk/shell.md
awk '/^```/ { if (is_program) exit; next } /^\/\/ src\/main.rs$/ { is_program = 1 } is_program' "$page" >src/main.rs
grep -qF '#[auris::main(' src/main.rs || fail "the page about the shell has no whole program"
# auris.toml alone chooses what a release does with the shell.
sed -i.bak 's/"shell"/"shell", "shell-off"/' Cargo.toml
for option in "" --release; do
  if CARGO_NET_OFFLINE=true auris build $option >"$work/text" 2>&1; then fail "shell-off in Cargo.toml was accepted"; fi
  grep -qF "a Cargo.toml asks for the feature shell-off of Auris" "$work/text" || { cat "$work/text"; fail "why not shell-off"; }
done
mv Cargo.toml.bak Cargo.toml
CARGO_NET_OFFLINE=true auris build >"$work/text" 2>"$work/other"
grep -qxF "$says_open" "$work/text" || { cat "$work/text"; fail "auris build does not name the shell"; }
grep -qF "$warns" "$work/other" || { cat "$work/other"; fail "no warning of the shell"; }
writes=$(wc -l <"$work/writes")
fake=$work/bin: auris flash --no-build --signed-start off --port "$work/port" >"$work/text"
grep -qF "The program has a shell, open to whoever has the cable" "$work/text" || { cat "$work/text"; fail "auris flash does not name the shell"; }
auris ota key device >/dev/null
# The last build is a development build. Each of these refuses it, and writes nothing.
open="a shell that is open to whoever has the cable"
writes=$((writes + 2))
not_written() { # <text> <command>
  local out
  if out=$(CARGO_NET_OFFLINE=true fake=$work/bin: auris "${@:2}" 2>&1); then echo "$out"; fail "not refused: auris ${*:2}"; fi
  grep -qF -- "$1" <<<"$out" || { echo "$out"; fail "no message: $1"; }
  [ "$(wc -l <"$work/writes")" -eq "$writes" ] || fail "written: auris ${*:2}"
  [ -z "$(find "$result" -name '*.ota')" ] || fail "a release was written: auris ${*:2}"
}
not_written "$open" flash --no-build --release --port "$work/port"
not_written "$open" flash --no-build --signed-start on --port "$work/port"
not_written "$open" ota recover --no-build --release --port "$work/port"
not_written "$open" ota sign --no-build
not_written "$open" ota sign --file "$result/flash.bin" --product device
# Nobody has said what a release does with the shell. A script cannot answer, so it gets the lines to add.
not_written 'release = "signed"' build --release
not_written 'release = "signed"' flash --release --port "$work/port"
not_written 'release = "signed"' flash --signed-start on --port "$work/port"
not_written 'release = "signed"' ota recover --release --port "$work/port"
not_written 'release = "signed"' ota sign
command cp -f auris.toml "$work/auris.toml"
# A person can answer. The first answer is `signed`, and goes into the file.
CARGO_NET_OFFLINE=true env -u CI -u AURIS_NO_INPUT -u LIBCLANG_PATH PATH="$plain_path" TERM=xterm-256color \
  /usr/bin/python3 -I - "$repo/target/project-tools/debug/auris" >"$work/text" <<'END'
import os, pty, select, sys, time
process, fd = pty.fork()
if process == 0:
    os.execv(sys.argv[1], [sys.argv[1], "build", "--release"])
seen, answered, end = b"", False, time.monotonic() + 600
while time.monotonic() < end:
    if not select.select([fd], [], [], 1)[0]:
        continue
    try:
        data = os.read(fd, 4096)
    except OSError:
        break
    if not data:
        break
    seen += data
    if not answered and b"it has no shell" in seen:
        answered = True
        os.write(fd, b"\r")
sys.stdout.buffer.write(seen)
code = os.waitstatus_to_exitcode(os.waitpid(process, 0)[1])
# There is no key yet, so this release is refused after the answer.
sys.exit(0 if answered and code == 1 else 1)
END
grep -qF "What does a release do with it?" "$work/text" || { cat "$work/text"; fail "no question"; }
grep -qF "nobody could use the shell of this release" "$work/text" || { cat "$work/text"; fail "a release without a key"; }
printf '\n[services.shell]\nrelease = "signed"\n' | cat "$work/auris.toml" - | cmp - auris.toml || fail "wrong answer in auris.toml"
not_written "nobody could use the shell of this release" flash --signed-start on --port "$work/port"
not_written "nobody could use the shell of this release" ota sign
# With a key of its own.
auris ota key device-shell --id 2 >"$work/text"
grep -qF 'shell::Access    (2, include_bytes!("../device-shell.pub")),' "$work/text" || { cat "$work/text"; fail "where the key belongs"; }
sed 's|"), &\[\])|"), \&[(2, include_bytes!("../device-shell.pub"))])|' src/main.rs >"$work/with-key.rs"
cp "$work/with-key.rs" src/main.rs
CARGO_NET_OFFLINE=true auris build --release --json >"$work/text"
/usr/bin/python3 -I - "$work/text" "$result/report.json" <<'END'
import json, sys
build, report = (json.load(open(name)) for name in sys.argv[1:])
assert (build["release"], build["shell"], build["open_shell"]) == (True, "signed", False), build
assert report["shell"] == {"kind": "signed", "built_in_commands": ["look"]}, report["shell"]
END
no_paths_in_report
LC_ALL=C grep -qaF "Changes the priority of a thread" "$result/app.bin" && fail "a release has commands that nobody chose"
# A look at the report leaves the release there, although the report is of a development build.
cksum "$result"/{flash.bin,flash.json,report.json,app.bin,bootloader.bin} >"$work/release"
CARGO_NET_OFFLINE=true auris inspect memory >/dev/null
CARGO_NET_OFFLINE=true auris explain auris-shell >/dev/null
cksum "$result"/{flash.bin,flash.json,report.json,app.bin,bootloader.bin} | cmp - "$work/release" ||
  fail "inspect or explain changed the last build"
auris ota sign --epoch 0 --no-build
rm "$result"/*.ota
CARGO_NET_OFFLINE=true auris ota sign --epoch 0 >"$work/text"
grep -qF "shell    only for the owner of a key" "$work/text" || { cat "$work/text"; fail "auris ota sign does not name the shell"; }
rm "$result"/*.ota
# Signed for the start, also if nobody says `--release`: the board has it on.
CARGO_NET_OFFLINE=true fake=$work/bin: auris flash --signed-start on --port "$work/port" >"$work/text"
grep -qxF "$says_signed" "$work/text" || { cat "$work/text"; fail "auris flash does not name the signed shell"; }
{ board_starts && grep -qF "slot A" "$work/start"; } || fail "the release does not start with signed start on"
CARGO_NET_OFFLINE=true fake=$work/bin: auris flash --port "$work/port" >"$work/text"
grep -qxF "$says_signed" "$work/text" || { cat "$work/text"; fail "a board with signed start on got no release"; }
LC_ALL=C grep -qaF "Sets the time of day" "$result/app.bin" && fail "a release without a clock has a command for one"
# With a clock, `auris time set` can set it, so there is no warning. Without a shell, nothing can.
cp auris.toml "$work/signed.toml"
printf '\n[services.clock]\ntime_zone = "UTC0"\n' >>auris.toml
out=$(CARGO_NET_OFFLINE=true auris build --release 2>&1) || { echo "$out"; fail "a signed release with a clock"; }
grep -qF "built-in commands: look and time" <<<"$out" || { echo "$out"; fail "the report does not name the command time"; }
if grep -qF "never knows the time" <<<"$out"; then echo "$out"; fail "a warning too many"; fi
LC_ALL=C grep -qaF "Sets the time of day" "$result/app.bin" || fail "the command time is missing"
CARGO_NET_OFFLINE=true auris ota sign --epoch 0 >/dev/null || fail "a signed release with a clock is refused"
rm "$result"/*.ota
sed -i.bak 's/release = "signed"/release = "off"/' auris.toml
out=$(CARGO_NET_OFFLINE=true auris build --release 2>&1) || { echo "$out"; fail "a release with a clock and no shell"; }
grep -qF "never knows the time" <<<"$out" || { echo "$out"; fail "no warning about the clock"; }
LC_ALL=C grep -qaF "Sets the time of day" "$result/app.bin" && fail "a release without a shell has its command"
rm auris.toml.bak
cp "$work/signed.toml" auris.toml
# With the commands that change something, and without a shell.
echo 'commands = ["look", "control"]' >>auris.toml
CARGO_NET_OFFLINE=true auris build --release >"$work/text"
grep -qF "built-in commands: look and control" "$work/text" || { cat "$work/text"; fail "the report does not name the commands"; }
LC_ALL=C grep -qaF "Changes the priority of a thread" "$result/app.bin" || fail "the chosen commands are missing"
printf '\n[services.shell]\nrelease = "off"\n' | cat "$work/auris.toml" - >auris.toml
if fake=$work/bin: auris flash --no-build --release --port "$work/port" 2>"$work/other"; then fail "an old choice was written"; fi
grep -qF "another choice for the shell" "$work/other" || { cat "$work/other"; fail "no word of the old choice"; }
CARGO_NET_OFFLINE=true auris build --release >"$work/text" 2>"$work/other"
if grep -qF "shell   " "$work/text"; then cat "$work/text"; fail "a release without a shell names one"; fi
if LC_ALL=C grep -qaF AurisShell "$result/app.bin"; then fail "a release without a shell has one"; fi
command cp -f "$work/auris.toml" auris.toml
# A development build is open again.
CARGO_NET_OFFLINE=true auris build >"$work/text" 2>"$work/other"
grep -qxF "$says_open" "$work/text" || { cat "$work/text"; fail "a development build is not open"; }
command cp -f device-shell.pub "$work/device-shell.pub"
rm device.pub device-shell.pub
command cp -f "$work/kept" "$work/board"
# The texts of log messages go into a file with the build ID, and never into the image.
rm -rf "$result/log"
if grep -qF "log texts" "$work/text"; then fail "it names log texts that are not there"; fi
sed 's/"esp32"/"esp32", "log"/' "$work/Cargo.toml" >Cargo.toml
cat >src/main.rs <<'END'
#![no_std]
#![no_main]
use auris::{Duration, ThreadCx, log};
#[auris::thread(priority = 2, stack = log::STACK)]
fn logs(cx: ThreadCx) -> ! {
    log::over_cable(cx)
}
#[auris::main(priority = 5, stack = 4096, threads = [logs])]
fn main(cx: ThreadCx) -> ! {
    loop {
        log::warn!("tank {} is at {} C", cx.now().as_micros() as u32, -61);
        cx.sleep(Duration::from_millis(500));
    }
}
END
CARGO_NET_OFFLINE=true auris build >"$work/text" 2>"$work/other"
if grep -qF "no thread that sends" "$work/other"; then fail "it does not see the thread of the log"; fi
id=$(sed -n 's/^  build ID    //p' "$work/text")
grep -qxF "  log texts   $result/log/$id.txt" "$work/text" || { cat "$work/text"; fail "auris build does not name the log texts"; }
printf 'auris log texts 1 %s\n0x0000\twarn\tsrc/main.rs\t11\ttank {} is at {} C\n' "$id" | cmp - "$result/log/$id.txt" ||
  fail "wrong log texts"
if LC_ALL=C grep -qaF "is at {} C" "$result/flash.bin"; then fail "a log text is in the image"; fi
# Another text of the same length is another build. The older one keeps its texts.
command cp -f "$result/log/$id.txt" "$work/texts"
cp src/main.rs "$work/first.rs"
sed 's/is at {} C/is at {} F/' "$work/first.rs" >src/main.rs
CARGO_NET_OFFLINE=true auris build >"$work/text"
other=$(sed -n 's/^  build ID    //p' "$work/text")
[ "$other" != "$id" ] || fail "another log text left the build ID as it was"
grep -qF "is at {} F" "$result/log/$other.txt" || fail "the new log text is missing"
cmp "$result/log/$id.txt" "$work/texts" || fail "the log texts of the older build have changed"
cp "$work/first.rs" src/main.rs
sed 's/, threads = \[logs\]//; /^#\[auris::thread/,/^}/d' src/main.rs >"$work/other.rs"
cp "$work/other.rs" src/main.rs
CARGO_NET_OFFLINE=true auris build >"$work/text" 2>"$work/other"
grep -qF "no thread that sends" "$work/other" || { cat "$work/other"; fail "no warning of a log that nobody sends"; }
[ "$(ls "$result/log" | wc -l)" -eq 3 ] || fail "the log texts of the older build are gone"
# With a shell beside the log, as a development build and as a release. Neither image has a text of the log.
sed 's/"esp32"/"esp32", "log", "shell"/' "$work/Cargo.toml" >Cargo.toml
cp "$work/device-shell.pub" .
printf '\n[services.shell]\nrelease = "signed"\n' >>auris.toml
cat >src/main.rs <<'END'
#![no_std]
#![no_main]
use auris::{Duration, ThreadCx, log, shell::{self, Access}};
const ACCESS: Access = Access::new("device", &[(2, include_bytes!("../device-shell.pub"))]);
#[auris::thread(priority = 2, stack = log::STACK)]
fn logs(cx: ThreadCx) -> ! {
    log::over_cable(cx)
}
#[auris::thread(priority = 3, stack = shell::STACK)]
fn console(cx: ThreadCx) -> ! {
    shell::over_cable(cx, &ACCESS, shell::commands![])
}
#[auris::main(priority = 5, stack = 4096, threads = [logs, console])]
fn main(cx: ThreadCx) -> ! {
    loop {
        log::warn!("tank {} is at {} C", cx.now().as_micros() as u32, -61);
        cx.sleep(Duration::from_millis(500));
    }
}
END
for option in "" --release; do
  CARGO_NET_OFFLINE=true auris build $option >"$work/text" 2>"$work/other"
  if grep -qF "no thread that sends" "$work/other"; then fail "it does not see the thread of the log beside a shell"; fi
  expected=$says_open
  [ -z "$option" ] || expected=$says_signed
  grep -qxF "$expected" "$work/text" || { cat "$work/text"; fail "the wrong shell beside a log: $option"; }
  id=$(sed -n 's/^  build ID    //p' "$work/text")
  grep -qF "is at {} C" "$result/log/$id.txt" || fail "no log texts beside a shell: $option"
  if LC_ALL=C grep -qaF "is at {} C" "$result/flash.bin"; then fail "a log text is in the image with a shell: $option"; fi
done
rm device-shell.pub
command cp -f "$work/auris.toml" auris.toml
cp "$work/Cargo.lock" Cargo.lock
cp "$work/Cargo.toml" Cargo.toml
cp "$work/main.rs" src/main.rs
# Another program on this board, without a signature: the bootloader has to refuse it.
command cp -f "$work/board" "$work/kept"
dd if="$work/unsigned.bin" of="$work/board" bs=4096 skip=32 seek=32 conv=notrunc 2>/dev/null
if board_starts 2>/dev/null; then fail "an unsigned program starts"; fi
command cp -f "$work/kept" "$work/board"
fake=$work/bin: auris flash --signed-start off --port "$work/port"
{ board_starts && grep -qF "slot A" "$work/start"; } || fail "the program does not start with signed start off"
if LC_ALL=C grep -qaF startkey "$result/bootloader.bin"; then fail "signed start is not off"; fi
# Off also works with a key file that is damaged, and the program is then as without a key.
echo "no key" >"$AURIS_HOME/keys/device.start.pem"
if auris build 2>"$work/other"; then fail "a build ignored a damaged key"; fi
grep -qF "move it away to build without a signature" "$work/other" || { cat "$work/other"; fail "no way out"; }
fake=$work/bin: auris flash --signed-start off --port "$work/port" 2>"$work/other"
grep -qF "This program is not signed" "$work/other" || { cat "$work/other"; fail "no warning"; }
cmp "$result/flash.bin" "$work/unsigned.bin" || fail "with a damaged key, the program is not as without one"
rm "$AURIS_HOME/keys/device.start.pem"
auris build >/dev/null
cmp "$result/flash.bin" "$work/unsigned.bin" || fail "without the key, a build is not as before"

# The compiler has to get the layout too, not only what puts the parts together. Its mark is a
# number that the code compares with, so it is in the bootloader and in the program. A program for
# Nano has no other version to look at, so it has no mark.
only_mark() {
  local file mark
  for file in "$result/bootloader.bin" "$result/app.bin"; do
    for mark in ES32 EL1M EL5K EN25; do
      if LC_ALL=C grep -qaF $mark "$file"; then
        [ $mark = "$1" ] || fail "$file is compiled for $mark, not $1"
      elif [ "$1:$file" != "EN25:$result/app.bin" ]; then
        [ $mark != "$1" ] || fail "$file is not compiled for $1"
      fi
    done
  done
}

# Lite in both sizes, and Nano. The stand-in has Micro at first, then 1 MB, 512 KB and 256 KB, and
# then Micro again.
micro_flash=$work/micro-flash.bin
auris build >/dev/null
only_mark ES32
command cp -f "$result/flash.bin" "$micro_flash"
cp auris.toml "$work/auris.toml"
choose() { sed "s/^profile = .*/profile = \"$1\"\nflash_size = \"$2\"/" "$work/auris.toml" >auris.toml; }
# What is behind the profile must stay, whatever it is.
/usr/bin/python3 -I - "$work/board" <<'END'
import sys
board = open(sys.argv[1], "r+b")
board.seek(0x100000)
board.write(b"\x33" * 0x300000)
END
# `end` is where slot A ends, and `boot_end` where the write of the bootloader ends.
for size in lite:1MB:lite-1m:0x80000:0x10000:444:EL1M lite:512KB:lite-512k:0x40000:0x10000:188:EL5K \
  nano:256KB:nano:0x40000:0xA000:188:EN25; do
  IFS=: read -r profile size layout end boot_end limit mark <<<"$size"
  choose "$profile" "$size"
  if fake=$work/bin: auris flash --no-build --port "$work/port" 2>"$work/other"; then
    fail "it wrote a build for another layout"
  fi
  grep -qF "profile was " "$work/other" || { cat "$work/other"; fail "no reason"; }
  auris build --json >"$work/build.json"
  only_mark "$mark"
  AURIS_PROFILE=$layout "$repo/scripts/flash_file.sh" "$result/bootloader/$built/auris-bootloader-esp32" \
    "$CARGO_TARGET_DIR/$built/device" 0.1.0 "$result/compare"
  cmp "$result/flash.bin" "$result/compare/all.img"
  no_paths "$result/flash.bin"
  "$repo/target/project-tools/debug/auris-pack" check "$layout" <(cat "$result/flash.bin" "$result/flash.bin") >"$work/start"
  grep -qx "bootloader number [1-9][0-9]*" "$work/start" || { cat "$work/start"; fail "the bootloader has no number"; }
  grep -qF "slot A" "$work/start" || { cat "$work/start"; fail "the bootloader does not start it"; }
  cp "$work/board" "$work/before"
  : >"$work/writes"
  fake=$work/bin: auris flash --no-build --port "$work/port"
  [ "$(paste -sd ' ' "$work/writes")" = "0x10000 0x1000" ] || fail "wrong writes: $(cat "$work/writes")"
  command cp -f "$result/app.bin" "$work/program.bin"
  command cp -f "$result/report.json" "$work/report.json"
  /usr/bin/python3 -I - "$work" "$result/flash.bin" "$end" "$boot_end" "$limit" "$profile" "$size" <<'END'
import json, sys
work, flash, end, boot_end, limit, profile, size = sys.argv[1:]
before, board, flash = (open(f, "rb").read() for f in (f"{work}/before", f"{work}/board", flash))
end, boot_end = int(end, 0), int(boot_end, 0)
assert len(board) == 4 << 20 and len(flash) == end
assert board[0x1000:boot_end] == flash[0x1000:boot_end]
assert board[0x10000:end] == flash[0x10000:]
for kept in (slice(0, 0x1000), slice(boot_end, 0x10000), slice(end, None)):
    assert board[kept] == before[kept], kept
# Both images say 1 MB, the smallest that there is.
assert [flash[at + 3] >> 4 for at in (0x1000, 0x10000)] == [0, 0]
build = json.load(open(f"{work}/build.json"))
assert (build["profile"], build["flash_size"]) == (profile, size), build
assert build["program_limit"] == int(limit) * 1024, build
# Only two slots need the thread that ends a trial. It has a stack of its own.
program = open(f"{work}/program.bin", "rb").read()
assert (b"auris trial" in program) == (profile != "nano")
assert len(json.load(open(f"{work}/report.json"))["stacks"]) == (3 if profile == "nano" else 4)
END
  # The largest program, to the last byte, and then one word more.
  full=$(full_program)
  fill $full
  auris build
  /usr/bin/python3 -I - "$result/report.json" <<'END'
import json, sys
program = json.load(open(sys.argv[1]))["budgets"][0]
assert program["bytes"] == program["limit_bytes"], program
END
  read -r constants code _ <<<"$full"
  fill "$constants" $((code + 16)) 16 16 16 16
  refuses 4 "the program is $((limit + 1)) KiB, but the limit is $limit KiB. Make it 16 bytes smaller"
  cp "$work/main.rs" src/main.rs
  # For the next one to refuse.
  auris build >/dev/null
done
for wrong in 'lite"' 'lite"\nflash_size = "2MB"' 'micro"\nflash_size = "1MB"' 'nano"\nflash_size = "32KB"' 'edge"'; do
  sed "s/^profile = .*/profile = \"$wrong/" "$work/auris.toml" >auris.toml
  # These settings stop everything before the build, so an old program stays, but cannot be written.
  : >"$work/writes"
  if fake=$work/bin: auris flash --no-build --port "$work/port" 2>/dev/null; then fail "wrong settings"; fi
  [ ! -s "$work/writes" ] || fail "it wrote with wrong settings"
  rm -f "$result/flash.bin"
  case $wrong in
    edge*) refuses 1 "the profile edge is planned and does not work yet. Use nano, lite or micro" ;;
    nano*) refuses 1 "the profile nano takes 256KB of flash, not 32KB" ;;
    micro*) refuses 1 "the profile micro takes 2MB of flash, not 1MB" ;;
    *MB*) refuses 1 "the profile lite takes 1MB or 512KB of flash, not 2MB" ;;
    *) refuses 1 "the profile lite needs a flash_size, which is 1MB or 512KB" ;;
  esac
done
# A layout that only Cargo.toml asks for.
cp "$work/auris.toml" auris.toml
sed 's/^\(auris = .*features = \[\)/\1"lite-1m", /' "$work/Cargo.toml" >Cargo.toml
refuses 1 "a Cargo.toml asks for the flash layout lite-1m, but auris.toml says micro"
for other in "lite 512KB" "nano 256KB"; do
  choose $other
  refuses 1 "chooses nano, lite-512k or lite-1m, so leave all of them out of Cargo.toml"
done
cp "$work/auris.toml" auris.toml
cp "$work/Cargo.toml" Cargo.toml
# Micro again, after the others were built in the same folder.
fake=$work/bin: auris flash --port "$work/port"
cmp "$result/flash.bin" "$micro_flash" || fail "Micro is not the same after the others"
/usr/bin/python3 -I - "$work/board" "$micro_flash" <<'END'
import sys
board, flash = (open(name, "rb").read() for name in sys.argv[1:])
assert board[0x1000:0x12000] == flash[0x1000:0x12000]
assert board[0x20000:0x100000] == flash[0x20000:]
assert board[0x100000:] == b"\x33" * 0x300000
END

# Leaves a good build behind.
auris build

# `auris test` and `auris bench` with the example that has tests, on a pseudo-terminal in place of
# the board, which prints what the chip would, and then in the emulator.
tested=$work/tested
cp -R "$repo/examples/tested" "$tested"
rm -rf "$tested/target"
sed -i.bak "s|\.\./\.\./|$repo/|" "$tested/Cargo.toml" && rm "$tested/Cargo.toml.bak"
cd "$tested"
# Usage: stand_in <what the board prints> <argument of auris>...
stand_in() {
  local text=$1 code=0 board_process
  shift
  rm -f "$work/port-name" "$work/writes"
  /usr/bin/python3 -I - "$work/port-name" "$work/writes" "$text" <<'END' &
import os, pty, sys, time, tty
name, writes, text = sys.argv[1:]
board, port = pty.openpty()
tty.setraw(port)
port_name = os.ttyname(port)
os.close(port)
open(name + ".new", "w").write(port_name)
os.rename(name + ".new", name)
def written():
    return os.path.exists(writes) and "0x1000" in open(writes).read()
while not written():
    time.sleep(0.1)
# Until `auris` has opened the port and listens.
time.sleep(4)
os.write(board, text.encode())
time.sleep(10)
END
  board_process=$!
  until [ -f "$work/port-name" ]; do sleep 0.1; done
  AURIS_TEST_DEV=$work/no-dev fake=$work/bin: auris "$@" --port "$(cat "$work/port-name")" >"$work/text" 2>"$work/other" || code=$?
  kill "$board_process" 2>/dev/null || true
  wait "$board_process" 2>/dev/null || true
  cat "$work/text" "$work/other"
  return "$code"
}
start=$'Auris bootloader 0\r\nslot A, version 0.1.0\r\n'
stand_in "$start"$'pass one\r\nskip two: why\r\ntest done: 1 passed, 0 failed, 1 skipped\r\n' test --locked ||
  fail "a good test failed"
grep -qxF "queue: ok" "$work/text" && grep -qxF "1 passed, 0 failed, 1 skipped" "$work/text" || fail "wrong result"
grep -qF "writes over the program on the board" "$work/other" || fail "it did not say what it does"
[ "$(paste -sd ' ' "$work/writes")" = "0x20000 0x1000" ] || fail "wrong writes: $(cat "$work/writes")"
if stand_in "$start"$'FAIL one\r\ntest done: 0 passed, 1 failed, 0 skipped\r\n' test queue; then
  fail "a failed test passed"
fi
grep -qF "queue: FAILED: 1 check failed: one" "$work/text" || fail "wrong message for a failed check"
if stand_in "$start"$'pass one\r\n' test --seconds 8; then fail "a test without an end passed"; fi
grep -qF "did not come within 8 seconds" "$work/text" || fail "wrong message without an end"
stand_in "$start"$'result reading: median 1 ns, 99% 1 ns, longest 1 ns\r\nbench done\r\n' bench ||
  fail "a measurement failed"
stored=$(echo benchmarks/clock-esp32-*.txt)
for text in "settings compiler: rustc " "settings [profile.release]" "settings board file: boards/device.toml" \
  "result reading: median 1 ns" "result size, "; do
  grep -qF "$text" "$stored" || { cat "$stored"; fail "not stored: $text"; }
done
rm -r benchmarks
if stand_in "$start"$'result a\r\npanic at src/a.rs:1: no\r\n' bench; then fail "a crash passed"; fi
[ ! -e benchmarks ] || fail "a crash stored results"
# The program that `flash` writes is not one of these.
[ -f "$result/test/queue/flash.bin" ] || fail "the test has no folder of its own"
if "$QEMU_FOLDER/qemu/bin/qemu-system-xtensa" --version >/dev/null 2>&1; then
  XDG_CACHE_HOME=${XDG_CACHE_HOME:-$HOME/.cache} auris test --emulator --locked >"$work/text" ||
    { cat "$work/text"; fail "the tests of the example failed in the emulator"; }
  cat "$work/text"
  grep -qxF "test done: 11 passed, 0 failed, 1 skipped" "$work/text" || fail "wrong counts in the emulator"
  grep -qxF "emulator, not hardware" "$work/text" || fail "it does not say that it was the emulator"
else
  echo "SKIPPED: the emulator is not installed, so no test of a project ran"
fi
rm -rf "$work"
echo "project tests done"
