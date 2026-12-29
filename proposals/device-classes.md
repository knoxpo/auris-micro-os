# Proposal: one interface for each kind of device

Status: **proposed** on 29 December 2026, and not agreed yet. Nothing of it is built. [Open
decisions](#open-decisions) are at the end. The main points were [tried in code](#what-was-tried) outside this
repository, only on the computer and in the emulator. **No real sensor and no real light was used.**

## What it is for

A program for a light sensor should not know which light sensor it is. Today it does: `auris::wiring` has a type for
each driver, and a driver from the registry has methods of its own. If the part changes, the program changes.

With this proposal, a program uses a **class**, such as "light sensor". The board file says which part and which
driver is behind it, with the options of that part. Another sensor is another few lines in the board file, and
the program stays the same to the letter.

## In short

- A class is a small Rust trait with a version, such as `sensor.light.v1`. What only some parts can do is a small
  trait of its own, such as `sensor.light.range.v1`.
- All traits are in one crate, `auris-device`, which depends only on `embedded-hal`.
- A program asks for an ability with a trait bound. If the part in the board file does not have it, the program does
  not compile, and the message says what to change.
- A driver says in its `Cargo.toml` what it provides, how it is connected and which options it has. The board
  file is checked against that. Nothing of the driver runs on the computer for it.
- In the trial, a light sensor through its class took 256 bytes more flash than a direct call, and a simple LED 36
  bytes more.

## How others do it

| System | What we take | What we do not take |
|---|---|---|
| Zephyr, [sensors](https://docs.zephyrproject.org/latest/hardware/peripherals/sensor/index.html) and [LEDs](https://docs.zephyrproject.org/latest/doxygen/html/group__led__interface.html) | The part and its options are in a file for the board. A [binding](https://docs.zephyrproject.org/latest/build/dts/bindings-syntax.html) gives type, default and allowed values, and the build checks them | One interface for all sensors, with a list of channels. A channel that a sensor does not have is only noticed when the program runs |
| Linux [IIO](https://www.kernel.org/doc/html/latest/driver-api/iio/core.html) and [LED class](https://www.kernel.org/doc/html/latest/leds/leds-class.html) | A driver declares what it supports and which range it has | Files with raw numbers that the program scales. An LED without brightness that takes any brightness and is just on |
| [embedded-hal](https://docs.rs/embedded-hal/latest/embedded_hal/) 1.0 | Small traits, one for each ability. Drivers know no chip | It ends at the bus, and has no trait for a sensor. An error type for each driver: then the program would depend on the part again |
| [ESPHome](https://esphome.io/components/light/) | The user picks a `platform` for a light in a file, and everything else stays | Abilities as a list that is looked at while the program runs. Slow changes and effects in the light itself |
| [Tock](https://github.com/tock/tock/blob/master/kernel/src/hil/sensors.rs) | One small trait for each kind of sensor, with a fixed unit | Callbacks. Its light value is a plain number of lux, without time, quality or error |

## What all classes share

```rust
/// Microseconds since the start of the chip.
pub struct Time(pub u64);

#[must_use]
pub struct Reading<T> {
    pub value: T,               // its type has the unit, such as Illuminance { millilux }
    pub at: Time,
    pub quality: Quality,
}

#[non_exhaustive]
pub enum Quality {
    Good,
    AtLeast,                    // the end of the range: the real value is there or above
    AtMost,                     // the smallest step: the real value is there or below
    Uncertain,                  // disturbed, or not calibrated
}

#[non_exhaustive]
pub enum Error {
    NoAnswer, Bus, Timeout, WrongDevice, Damaged, NotStarted, NoValue(Reason), Unsupported, Fault,
}
```

- **There is a reading or an error.** A failure never becomes a number that looks real, and never "off". How old a
  reading may be is for the program to say. It has `at` for that.
- **One error type for all drivers.** A program can then say what to do about "nobody answers" once. The exact
  error of the bus is lost. Who needs it uses the driver directly.
- `Reading` and the limits below should also be `non_exhaustive`, with a function `new`, so that a field can be
  added later. The trial did not have that yet.
- Whole numbers and no floating point.
- **No trait for everything.** Each class has its own method with its own unit. Only these types are shared.

### Threads and async

A driver is written once, with async methods that take `&mut self`. The board module has two ways in:

| Where | Bus and delay | The program writes |
|---|---|---|
| A thread | Put the thread to sleep, as today | `wait(room.measure())` |
| An async task | Async | `room.measure().await` |

In a thread, nothing is left to wait for when the bus returns, so `wait` asks the future once and needs no
executor. If a device for a task is used with `wait`, it panics. A method always ends by itself, also if the
part never answers. If a task drops the future halfway, the next call has to start anew.

The I2C bus that the board module hands out is not async yet, although the driver of the chip below it is. Until
then, a task can use such a driver only in the way of a thread, and then all tasks of that thread wait. The
trial used a simulated async bus.

## Light sensor

For BH1750, VEML7700 and OPT3001 (AD-058).

```rust
pub mod light_sensor::v1 {
    pub struct Illuminance { pub millilux: u32 }

    /// With the settings of the board file.
    pub struct Limits { pub step: Illuminance, pub most: Illuminance, pub takes_ms: u32 }

    /// sensor.light.v1
    pub trait LightSensor {
        fn limits(&self) -> Limits;
        /// Measures once.
        async fn measure(&mut self) -> Result<Reading<Illuminance>, Error>;
    }

    /// sensor.light.continuous.v1
    pub trait Continuous: LightSensor {
        async fn start(&mut self) -> Result<(), Error>;
        /// Waits until there is one that nobody had yet.
        async fn next(&mut self) -> Result<Reading<Illuminance>, Error>;
        async fn stop(&mut self) -> Result<(), Error>;
    }

    /// sensor.light.range.v1
    pub trait Range: LightSensor {
        /// The finest steps that still reach this far. Unsupported if nothing does.
        async fn reach(&mut self, most: Illuminance) -> Result<Limits, Error>;
    }
}
```

- **Too bright** is `AtLeast` with the end of the range. **Too dark** is `AtMost` with the smallest step. It is
  never 0 lx, because the part cannot know that. Tests in the trial saw this from all three drivers.
- **Range and resolution** belong together, so a program asks how far it has to reach, and not for the word that one
  part has for it. Most programs never ask. The options in the board file decide.
- **What a part cannot do** has no method. A BH1750 has no number that says what it is, so its driver never says
  `WrongDevice`. If it loses its power for a moment between two calls of `next`, it answers 0 and the driver says
  `AtMost`. Its page has to say so.
- Left out: an interrupt at a limit, and the light of single colours. Both can become a trait of their own later.

## Light

```rust
pub mod light::v1 {
    /// Light output, not what the eye sees: half of it looks much brighter than half.
    pub struct Brightness(pub u16);
    pub struct Rgb { pub red: u8, pub green: u8, pub blue: u8 }

    /// light.v1
    pub trait Light {
        async fn turn(&mut self, on: bool) -> Result<(), Error>;
        /// What was last accepted. None after an error. Nothing measures the light itself.
        fn is_on(&self) -> Option<bool>;
    }

    /// light.dim.v1
    pub trait Dim: Light {
        /// Stays while the light is off, and does not turn it on.
        async fn set_brightness(&mut self, to: Brightness) -> Result<(), Error>;
    }

    /// light.color.v1
    pub trait Color: Dim {
        async fn set_color(&mut self, to: Rgb) -> Result<(), Error>;
    }

    /// light.many.v1, a strip or a bank
    pub trait Lights {
        type Value: Copy;       // Rgb, or Brightness
        fn count(&self) -> usize;
        /// From `first` on. The others stay. All of them change at once.
        async fn write(&mut self, first: usize, values: &[Self::Value]) -> Result<(), Error>;
    }
}
```

| Part | Provides |
|---|---|
| LED on a pin (AD-027) | `light.v1` |
| LED on a PWM output (AD-180) | `light.v1`, `light.dim.v1` |
| RGB LED on three PWM outputs | `light.v1`, `light.dim.v1`, `light.color.v1` |
| WS2812 or SK6812 strip (AD-181) | `light.many.v1` with `Rgb` |
| Controller with constant current (AD-182) | `light.many.v1` with `Brightness` |

- **A simple LED pays for no colour.** Its driver has no field and no code for it. In the trial, with made-up
  pins of one byte, it took 3 bytes, and an RGB LED with three pins 10.
- A program for `Light` works with the first three, without a change.
- Slow changes, blinking, effects and the correction for the eye are above this layer, and the same for each part.
- **A light with a chip of its own stays on after a panic.** Pins and PWM outputs go off then, as today. The page of
  each driver has to say which one it is.

## How a program asks for an ability

```rust
use auris_device::{light_sensor::v1::LightSensor, wait};

fn show(cx: &ThreadCx, mut room: impl LightSensor) -> ! {
    loop {
        match wait(room.measure()) {
            Ok(light) => println!("{} mlx, {:?}", light.value.millilux, light.quality),
            Err(error) => println!("no light value: {error:?}"),
        }
        cx.sleep(Duration::from_millis(1000));
    }
}

show(&cx, board.room.in_thread(&cx))
```

`in_thread` gives only what the class has. The type of the driver is hidden, so the program cannot come to
depend on the part by accident. `part_in_thread` gives the driver itself, for the rare program that needs it.
The name says what is lost.

A program that needs `Continuous` writes `impl LightSensor + Continuous`. With a driver that cannot do it, this
is what the trial printed, a little shortened. The real VEML7700 can measure continuously, and only the driver
of the trial left it out:

```text
error[E0277]: `impl LightSensor + ...::Range` cannot measure continuously
89 |     program::run(&cx, mine.room.in_thread(&cx))
   |                       ^^^^^^^^^^^^^^^^^^^^^^^^ this program needs it
   = note: choose a driver in the board file that provides `sensor.light.continuous.v1`
```

There is no question at run time, and no `dyn`. A program with several unlike sensors in one list needs an `enum`.

## The board file

Before and after another sensor is put in. The program is the same file:

```toml
[devices.room]                      [devices.room]
class = "sensor.light.v1"           class = "sensor.light.v1"
driver = "auris-bh1750"             driver = "auris-veml7700"
bind = { bus = "i2c0" }             bind = { bus = "i2c0" }
address = 0x23                      address = 0x10
resolution = "half-lux"             gain = "quarter"
                                    exposure_ms = 200
```

`class` is new and optional. It says what the place needs, so a driver of another kind is refused at this line,
and not somewhere in the program. The person adds the package once with `auris add auris-veml7700`.

The options stand beside `address`, as the settings of the drivers do today. These messages are from the trial:

```text
room.toml:18: resolution of auris-bh1750 has to be one of: half-lux, one-lux, four-lux. It is fine
room.toml:18: unknown setting resolution in [devices.room]. The settings there are: driver, class, bind, address, gain, exposure_ms
room.toml:18: exposure_ms of auris-veml7700 has to be one of: 25, 50, 100, 200, 400, 800. It is 120
room.toml:17: HW-008: auris-bh1750 cannot have the address 0x24, only: 0x23, 0x5c
room.toml:15: HW-008: the project has no driver auris-tsl2591. Add it with `auris add auris-tsl2591`. It has: ...
room.toml:15: room has to be sensor.distance.v1, but auris-bh1750 provides only: sensor.light.v1, ...
```

## A driver from the registry

Its `Cargo.toml` says everything that the board file needs:

```toml
[package.metadata.auris]
schema = 1
kind = "driver"
adi = 2                         # new: the rules below
device = "Veml7700"             # new: the name of the Rust type
provides = ["sensor.light.v1", "sensor.light.range.v1"]
stack_bytes = 0                 # measured before it is published
heap = false

[package.metadata.auris.bind.bus]
type = "i2c"
addresses = [0x10]              # new

[package.metadata.auris.options.gain]           # new
type = "choice"                 # or "flag" or "number"
values = ["eighth", "quarter", "one", "two"]
default = "eighth"

[package.metadata.auris.options.exposure_ms]
type = "number"                 # with min and max, or one_of
one_of = [25, 50, 100, 200, 400, 800]
default = 100
```

An option without a default has to be in the board file. `bind` also needs the new types `"pwm"` and `"spi"` for
lights.

**Rules of `adi = 2`.** The crate has `Bind`, `Options`, an enum for each choice, and one constructor that does
nothing on the bus yet. The board module calls it like this, with names instead of an order that somebody could
mix up:

```rust
::auris_veml7700::Veml7700::new(
    ::auris_veml7700::Bind { bus },
    clock,                      // delay and time
    ::auris_veml7700::Options { address: 0x10, gain: ::auris_veml7700::Gain::Quarter, exposure_ms: 200 },
)
```

Packages with `adi = 1` still build, but a board file cannot name them.

**What runs on the computer:** nothing of the driver. The text of its `Cargo.toml` is read, and Rust code is
written from it. Names from the metadata are checked first: only letters, digits and `_`, and never a path. A
build script of the driver is another matter, with the [rules that
exist](../docs/packages.md#packages-that-run-code-on-your-computer).

**Where the package is.** `auris build` knows that from Cargo already. The macro `board!` does not, and it also
runs in an editor and in plain `cargo build`. It can ask Cargo with `cargo metadata --offline --locked`, which
runs nothing of a package. In the trial, a macro did this in the middle of a build and got its answer. The
question took 0.2 s in an Auris project. An editor was not tried. A project without a driver from outside does
not ask.

**How `provides` and `uses` are checked:**

| What | Where |
|---|---|
| `class` in the board file is in `provides` | `auris build` and `auris board check`, before anything is compiled |
| The driver really has what it provides | The compiler. `in_thread` returns all of these traits, so a false promise does not compile. This was tried |
| Names that Auris does not know | They are allowed, and `in_thread` leaves them out |
| `uses` of a package fits the other packages | As today, by name and version |
| The program needs an ability | The compiler, as above |

## Where the traits live

**One crate, `auris-device`,** with a module for each class. The parts of it that a program does not use take no
flash. A crate for each class would need one more for the shared types, and more versions that have to fit.

**Licence:** MIT or Apache-2.0, not the MPL of the system. Everybody who writes a driver depends on it, and it
should also be useful without Auris. `LICENSING.md` gets a line for it.

### It must exist only once in a program

This is the hardest part, and the trial showed it. Auris comes from Git today, and a driver from the registry.
If each brings its own copy of `auris-device`, they are two different crates for Rust. The driver then "does not
implement" the trait, although it does. These ways were tried:

| Way | Result |
|---|---|
| In the repository of Auris, and a copy in the registry | Does not compile: two copies |
| The same, with one entry in the project's `Cargo.toml` | Works, also on a computer without the registry's settings if the project has no driver from there |
| Auris itself takes it from the registry | Works, but nobody can use Auris without the settings of the registry, not even for `hello` |

The entry replaces the copy of the registry with the one of Auris. `auris new` writes it, with the same tag as
for `auris`:

```toml
[patch."sparse+https://packages.auris.knoxpo.com/index/"]
auris-device = { git = "https://github.com/knoxpo/auris-micro-os", tag = "..." }
```

`auris build` checks that there is only one `auris-device`. There are two if a driver needs a newer one than this
version of Auris has. Then the message has to say "update Auris", because the one of Rust is hard to understand.

Later, with `auris-device` on crates.io, all take the same one and the entry goes away. That was not tried.

**What the names mean for this.** `auris publish` refuses names of Auris itself, and a dependency on them.
`auris-device` has to be the one exception: `auris publish` lets it in, a driver may depend on it, and `auris
add` accepts it from the registry. All other names stay refused. On crates.io, the name has to belong to the
owner before `auris add` and `auris build` accept it from there. A driver keeps its name, such as
`auris-bh1750`, and says in its `Cargo.toml` what it is.

### Versions

A published package cannot be changed, so `sensor.light.v1` never changes either. No method is added to a trait
and none gets another meaning. A new ability is a new trait. If a class really has to change:

1. `auris-device` 1.1 gets a module `light_sensor::v2` beside `v1`. `v1` stays for good.
2. A driver for `v2` also works in an old program, because the crate brings `v1` for everything that has `v2`.
3. An old driver works in a new program too: the board module puts `FromV1` around it.
4. A driver has only one of the two in its code. With both, Rust refuses it.

This worked in the trial in both directions, with a made-up `v2` that has a limit for the time. It needs a way
to express each version with the other. If there is none, the old driver needs a new version, and `auris build`
says so.

**`auris-device` 2.0 must never come**, because then all drivers of the registry are for the other copy. So the
shared types are `non_exhaustive`, and the first version has to be tried with several parts before it is
published.

## What it costs

ESP32, built as a release at opt-level `s`. The flash is all that a program loads. Each program does the same
with one device. "Direct" is the driver `auris-bh1750` as it is on its branch today, called without a class.

| Light sensor BH1750 | Micro, flash | Nano, flash | RAM that is reserved |
|---|---|---|---|
| Only the bytes on the bus, by hand | 53,068 | 48,768 | 17,404 and 15,344 |
| Direct | +56 | +52 | The same |
| Class, with a driver only for threads | +112 | +112 | The same |
| Class, one async driver for threads and tasks | **+312** | **+312** | The same |

| Light | Micro, flash | Nano, flash |
|---|---|---|
| `Light` of today, direct | 42,400 | 38,092 |
| `Light` of today, with the trait on it | +0 | +0 |
| A new driver for a pin, through the class | +36 | +36 |
| PWM output, direct | 42,512 | 38,228 |
| PWM output, through `Dim` | +140 | +116 |
| Three PWM outputs, through `Color` | +324 | +296 |

One measurement in the emulator, with a bus and a delay that do nothing:

| | Instructions | Most stack of the thread |
|---|---|---|
| Bus by hand | 77 | 352 bytes |
| Direct | 103 | 352 bytes |
| Class, only for threads | 140 | 368 bytes |
| Class, async driver | 193 | 464 bytes |
| LED, direct and through the class | 13 and 13 | 320 bytes both |

- The stack includes what the kernel saves at an interrupt, so small differences do not show in it. The async
  driver needs at least 112 bytes more than the direct one.
- 90 more instructions are nothing beside the 180 ms of the measurement.
- A task holds 68 bytes for `measure` instead, and 24 for the driver.
- A second driver for threads would save 200 bytes, but each driver would exist twice. That is not worth it.
- Nano has 188 KiB for the program, and the class takes 0.3 KiB of it. A program without a device of a class
  pays nothing.

Nothing was measured on a real board. The emulator does not show real times.

## Temperature, distance and the next classes

These fit the same shape, and were compiled and tested with made-up answers:

```rust
/// sensor.temperature.v1
pub trait TemperatureSensor { async fn measure(&mut self) -> Result<Reading<Temperature>, Error>; }   // millicelsius
/// sensor.distance.v1
pub trait DistanceSensor { async fn measure(&mut self) -> Result<Reading<Distance>, Error>; }         // millimeters
```

A distance sensor that gets no light back says `Error::NoValue(WeakSignal)`, as `NoDistance` does today. A part with
temperature and humidity provides both classes. How two owners share one part is open.

A button waits for an event instead: `async fn next(&mut self) -> Result<Event, Error>`. A motor needs more
thought: what was wanted, what was accepted and what was measured are three things, and it needs a safe state.
It gets its own proposal.

**To add a class:** the value with its unit, one trait with at most four methods, a trait for each extra
ability, a simulated device, tests that every driver of the class has to pass, and two unlike parts before the
version is final.

## The drivers that exist

| Driver | Class | What changes |
|---|---|---|
| `auris-gpio-led` | `light.v1` | The trait on today's `Light`. No flash in the trial |
| `auris-mock-indicator` | `light.v1` | The same. It still goes off when it is dropped |
| `auris-pwm`, part of the system | None | It stays a plain output. A new driver for a dimmable light uses it |
| `auris-ds18b20` | `sensor.temperature.v1` | The trait on today's type, after the light classes |
| `auris-vl53l0x` | `sensor.distance.v1` | The same |
| `auris-adc-voltage` | `sensor.voltage.v1` | Later |
| `auris-gpio-button` | `button.v1` | Later |
| `auris-bh1750`, not published yet | `sensor.light.v1` and both extras | It gets the class **before** its first version is published. Its blocking methods go away |

**Programs that exist go on without a change.** `board.light.set(true)` and `board.distance.measure(&cx)` stay.
The same fields also get `in_thread(&cx)`, so that a program can change to the class when it wants. It has to be
that way for drivers of Auris too, or the program would change when a part from the registry replaces one of
them.

`auris-i2c-device` and `auris-spi-device` stay for parts without a driver of `adi = 2`.

## Simulated devices

`auris-device` with the feature `simulated`, only for tests on the computer:

```rust
let answers = [Ok((300_000, Quality::Good)), Ok((1_000_000, Quality::AtLeast)), Err(Error::NoAnswer)];
let mut room = SimulatedLightSensor { answers: &answers, next: 0, limits };
```

It gives one answer after the other, so a test can also have a sensor that fails. `SimulatedLight` keeps what it
was told, and fails if the test wants that. So the logic of a program is tested without a part, a bus or a chip.
A driver itself is tested one layer below, with a simulated bus.

## Steps

| Step | Work | Done when |
|---|---|---|
| 1 | `auris-device` with the shared types, both light classes, the simulated devices, and tests for all drivers of a class. The traits on today's `Light` and `Indicator` | One program for `Light` runs with an LED on a pin and with a new driver for one on PWM. Both are tested on the computer. `hello` and `buttons` stay the same to the byte |
| 2 | `adi = 2`: `device`, `options`, `addresses` and the new types of `bind` in the metadata. `auris build`, `auris board check` and `board!` read them from the packages of the project | A board file names a driver that is not in the list in `tools/board`. Each refusal above has a test. A false `provides` does not build |
| 3 | `auris-bh1750` with the class, and a driver for VEML7700, each from its datasheet | The same program file runs in the emulator with both, and only the board file and the dependency differ. A test compares the program file |
| 4 | The exception for `auris-device` in `auris publish`, `add` and `build`, and the entry in `auris new` | `scripts/registry_test.sh` publishes the crate and both drivers in its own registry, changes the sensor in a project, and runs both images. A project with two copies is refused with a clear message |
| 5 | A strip with WS2812 and an RGB LED | One program for `Lights` runs with a strip and a simulated one, and `Color` with an RGB LED. The times on the wire are measured on the ESP32 |
| 6 | Both light sensors and all lights with real parts | A person sees each light do what the program says. Both sensors are compared with a lux meter in the dark, in a room and in daylight. Until then, every page says "only simulated" |
| 7 | Temperature and distance | `auris-ds18b20` and `auris-vl53l0x` have their class, and all programs of today build without a change |

Version 1.0 of the crate is published only after step 6. Until then it can change, and so can the drivers.

## Open decisions

| Decision | Recommendation |
|---|---|
| One crate, or one for each class? | One, `auris-device` |
| Its licence? | MIT or Apache-2.0 |
| Where does it come from? | The repository of Auris, with a copy in the registry and the entry in `auris new`. On crates.io when the owner wants an account there. The name should be reserved early |
| May the first drivers be published before step 6? | Yes, but as `0.x`, together with `auris-device` as `0.x`. **Then each change of the crate from 0.1 to 0.2 makes all drivers for 0.1 useless** until they get a new version. The other way is to publish nothing before |
| Drivers only async, or also blocking? | Only async. One driver for both, for 200 bytes |
| One error type for all classes? | Yes. A program should not depend on the part because of an error |
| Hide the type of the driver? | Yes, with `part_in_thread` as the way out |
| Has the macro `board!` to ask Cargo? | Yes, if the board file names a driver from outside. The other way is a file that `auris build` writes, which can be old in an editor |
| Is `class` in the board file required? | No, but `auris board init` and all examples write it |
| Brightness as light output or as the eye sees it? | Light output. The correction is one function beside it |

## What was tried

On 29 December 2026 on a Mac, outside this repository, with Rust 1.100.1 and the pinned compiler for the ESP32.
The code was thrown together for this page and is not in the repository.

- **The same program file with three sensors.** Drivers for BH1750, VEML7700 and OPT3001, a program that reads
  the metadata and the board file and writes the board module, and a simulated I2C bus. Only the board file
  changed, because the project had all three drivers as dependencies. In the emulator, all three said 300 lx:
  300,000, 299,980 and 300,000 mlx.
- **Both kinds of waiting.** The BH1750 driver ran in a thread and in an async task. In 541 ms of measuring, another
  task of the same thread ran 54 times.
- **On the computer**, seven tests: one program with four lights, brightness and colour, a strip, a simulated
  sensor, too dark and too bright with all three drivers, two versions of a class, and temperature and distance.
- **Six wrong board files,** a missing ability, a false `provides`, and a program that names something of one
  part. All were refused, with the messages above.
- **Two copies of the crate,** with a small registry and a Git repository made for it, and stand-ins for `auris`
  and a driver.
- The crate and all drivers of the trial also build for RISC-V. They did not run there.

What it does not show: **the register numbers of VEML7700 and OPT3001 were written from memory and not compared
with a datasheet**, and the simulated bus has the same ones. So these two drivers only show that the interface
fits, not that they would work. The trial had a generator of its own, not the one in `tools/board`, and only for
sensors on I2C. The lights were put together by hand. The strip was only compared with its bytes on the
computer. Nothing ran on an ESP32.
