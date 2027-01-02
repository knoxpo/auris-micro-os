# Proposal: one interface for each kind of device

Status: **agreed on 29 December 2026**, with the recommendation in each of the [twelve decisions](#open-decisions) at the
end. [Step 1](#step-1-as-built), [step 2](#step-2-as-built), [step 3](#step-3-as-built) and [step 4](#step-4-as-built) are built, the others are not. Before that, the main points were [tried in
code](#what-was-tried) outside this repository, only on the computer and in the emulator. **No real sensor and no real light was used.**

## What it is for

A program for a light sensor should not know which light sensor it is. Today it does: `auris::wiring` has a type for
each driver, and a driver from the registry has methods of its own. If the part changes, the program changes.

With this proposal, a program uses a **class**, such as "light sensor". The board file says which part and which
driver is behind it, with the options of that part. Another sensor is a few other lines in the board file, and the
program stays the same to the letter.

## In short

- A class is a small Rust trait with a version, such as `sensor.light.v1`. What only some parts can do is a trait of
  its own, such as `sensor.light.continuous.v1`.
- All traits are in one crate, `auris-device`. A program reaches it as `auris::device`, so it still needs only `auris`.
- A program asks for an ability with a trait bound. If the part cannot do it, the program does not compile, and the
  message says what to change.
- A driver says in its `Cargo.toml` what it provides, how it is connected and which options it has. The board file is
  checked against that. Nothing of the driver runs on the computer for it.
- Through its class, a light sensor took 264 bytes more flash than a direct call, and a simple LED 36 bytes more.

## How others do it

| System | What we take | What we do not take |
|---|---|---|
| Zephyr, [sensors](https://docs.zephyrproject.org/latest/hardware/peripherals/sensor/index.html) and [bindings](https://docs.zephyrproject.org/latest/build/dts/bindings-syntax.html) | The part and its options are in a file for the board, and the build checks them | One interface for all sensors. A value that a sensor does not have is only noticed when the program runs |
| Linux [IIO](https://www.kernel.org/doc/html/latest/driver-api/iio/core.html) and [LED class](https://www.kernel.org/doc/html/latest/leds/leds-class.html) | A driver declares what it supports and which range it has | Raw numbers that the program scales |
| [embedded-hal](https://docs.rs/embedded-hal/latest/embedded_hal/) 1.0 | Small traits, one for each ability | An error type for each driver: then the program depends on the part again |
| [ESPHome](https://esphome.io/components/light/) | The user picks a `platform` for a light in a file | Effects in the light itself |
| [Tock](https://github.com/tock/tock/blob/master/kernel/src/hil/sensors.rs) | One small trait for each kind of sensor, with a fixed unit | Callbacks, and values without time, quality or error |

## What all classes share

```rust
/// Microseconds since the start of the chip.
pub struct Time(pub u64);

#[non_exhaustive]
pub struct Reading<T> {
    pub value: T,               // its type has the unit, such as Illuminance { millilux }
    pub at: Time,               // when the driver got it
    pub quality: Quality,
}

#[non_exhaustive]
pub enum Quality {
    Good,
    AtLeast,                    // the end of the range: the real value is there or above
    AtMost,                     // too little to tell from nothing: the real value is there or below
    Uncertain,                  // disturbed, not calibrated, or perhaps an old value
}

#[non_exhaustive]
pub enum Error {
    NoAnswer, Bus, Timeout, WrongDevice, Damaged, NotStarted, NoPower, Restarted,
    NoValue(Reason), Unsupported, Fault,
}
```

- **There is a reading or an error.** A failure never becomes a number that looks real, and never "off".
- **A driver has to know that a value is new.** It looks at the ready flag of the part, or waits for the longest time
  that the maker gives. If it can do neither, the value is `Uncertain`.
- **One error type for all drivers.** Who needs the exact error of the bus uses the driver directly.
- Whole numbers and no floating point. `non_exhaustive` means that a field or a case can be added later.

Four rules for the traits, because a published trait can never change:

1. **Each method name is there once in the crate:** `measure_light`, `measure_temperature`. If two classes both had
   `measure`, a program with a part that has both would not compile.
2. **No trait brings another one along.** A program lists what it needs, such as `impl LightSensor + ContinuousLight`.
   So an extra still fits when its class gets a second version.
3. **Each trait also works for `&mut T`,** so a program can lend a device to a function and use it again.
4. **What a method does after an error is part of the trait,** and so is what holds before the first call.

### Threads and async

A driver is written once, with async methods that take `&mut self`. The board module has two ways in:

| Where | Bus and delay | The program writes |
|---|---|---|
| A thread | Put the thread to sleep, as today | `wait(room.measure_light())` |
| An async task | Async | `room.measure_light().await` |

In a thread, nothing is left to wait for when the bus returns, so `wait` asks once and needs no executor. **So a driver
may await only the bus and the clock that it was given.** A driver that waits for something else compiles, and then
panics in `wait`. The common tests find that, and the message names both possible causes. If a task drops a call
halfway, the next one starts anew.

The I2C bus of the board module is not async yet. Until then, all tasks of a thread wait during a transfer. The trial
used a simulated async bus.

## Light sensor

For BH1750, VEML7700 and OPT3001 (AD-058).

```rust
pub mod light_sensor::v1 {
    pub struct Illuminance { pub millilux: u32 }

    pub struct LightLimits {
        pub finest: Illuminance,    // the smallest step there is, not that of every value
        pub most: Illuminance,
        pub usual_ms: u32,          // about how long measure_light takes. No promise
    }

    /// sensor.light.v1
    pub trait LightSensor {
        fn light_limits(&self) -> LightLimits;
        /// Measures once. Ends a continuous measurement.
        async fn measure_light(&mut self) -> Result<Reading<Illuminance>, Error>;
    }

    /// sensor.light.continuous.v1
    pub trait ContinuousLight {
        async fn start_light(&mut self) -> Result<(), Error>;
        /// Waits until there is a value that nobody had yet. After an error, the next call starts the part again.
        /// `NotStarted` only before `start_light`, and after `stop_light` or `measure_light`.
        async fn next_light(&mut self) -> Result<Reading<Illuminance>, Error>;
        async fn stop_light(&mut self) -> Result<(), Error>;
    }
}
```

- **Too bright** is `AtLeast` with `most`. **Too dark** is `AtMost`, for every count that the part can also show in full
  darkness. By their datasheets that is up to 3 for all three parts. It is never 0 lx.
- **A value is corrected.** VEML7700 is not linear in bright light: 10,000 lx from the plain factor are 14,800 lx. The
  [maker's formula](https://www.vishay.com/docs/84323/designingveml7700.pdf) belongs into the driver. In whole numbers
  it takes 212 bytes, and is at most 0.007 % away from the formula. The maker says that it holds up to around
  100,000 lx, so the driver says `AtLeast` above that. With the two high gains, more than 1,000 lx is `Uncertain`.
- **VEML7700 has no ready flag,** and keeps its old value until the next one is done. Its maker says that the exposure
  can take 30 % longer. So the driver always waits 130 %, and 2.5 ms to wake up.
- A BH1750 has no number that says what it is, so its driver never says `WrongDevice`. If it loses its power for a
  moment between two calls, it answers 0, and the driver says `AtMost`. Its page has to say so.
- **Left out: changing the range from the program.** That would override what the person chose in the board file, for a
  need that nobody has yet. It can come later as a trait of its own. So can an interrupt at a limit.

## Light

```rust
pub mod light::v1 {
    /// Light output, not what the eye sees: half of it looks much brighter than half.
    pub struct Brightness(pub u16);
    pub struct Rgb { pub red: u8, pub green: u8, pub blue: u8 }

    /// light.v1
    pub trait Light {
        async fn turn(&mut self, on: bool) -> Result<(), Error>;
        /// What was last accepted. None before the first `turn` and after an error. Nothing measures the light.
        fn is_on(&self) -> Option<bool>;
    }

    /// light.dim.v1
    pub trait Dim {
        /// Full at the start. Does not turn the light on. Above 0, it never becomes dark.
        async fn set_brightness(&mut self, to: Brightness) -> Result<(), Error>;
        fn brightness_steps(&self) -> u16;
    }

    /// light.color.v1
    pub trait Color {
        /// White at the start.
        async fn set_color(&mut self, to: Rgb) -> Result<(), Error>;
    }

    /// light.strip.v1 with Rgb, light.bank.v1 with Brightness
    pub trait Lights {
        type Value: LightValue;     // has LightValue::OFF
        fn count(&self) -> usize;
        fn steps(&self) -> u16;
        /// From `first` on. The others stay, and all of them change at once. Each call can send everything, so write
        /// many at once and not one after the other.
        async fn write(&mut self, first: usize, values: &[Self::Value]) -> Result<(), Error>;
        async fn fill(&mut self, value: Self::Value) -> Result<(), Error>;
    }
}
```

| Part | Provides |
|---|---|
| LED on a pin (AD-027) | `light.v1` |
| LED on a PWM output (AD-180) | `light.v1`, `light.dim.v1` |
| RGB LED on three PWM outputs | `light.v1`, `light.dim.v1`, `light.color.v1` |
| WS2812 strip (AD-181) | `light.strip.v1` |
| Bank of outputs, or an LED controller (AD-182) | `light.bank.v1` |

- **After an error, the next call repairs it.** The driver keeps what the program wanted apart from what was accepted,
  and each call sends all of it. So `set_brightness` after a failed `turn(true)` turns the light on.
- **After a restart, a light with a chip of its own still shows what it showed.** The driver does not know it, so
  `is_on` is `None`, and the program calls `turn` first. After a panic such a light stays on too. Pins and PWM outputs
  go off, as today. The page of each driver says which kind it is.
- **A strip or a bank as one light.** With `class = "light.v1"` in the board file, the board module puts `AsOne` around
  it. All its LEDs then behave as one, and a program for `Light` works with it, also with a strip of one LED.
- **A simple LED pays for no colour.** Without its pin and its clock, its driver has 2 bytes.
- **A bank belongs to one owner.** A single output of a PCA9685 for a dimmed LED, or three of them as an RGB LED, does
  not work yet. That needs PWM outputs that are async, which `embedded-hal-async` does not have.
- SK6812 with a fourth, white LED needs a value type of its own, later. The first version has three colours.
- Slow changes, blinking, effects and the correction for the eye are above this layer.

### A strip needs an output without pauses

**The SPI driver of today cannot send to a WS2812 strip.** It sends pieces of 64 bytes and the clock pauses between them.
With three SPI bits for one bit of the strip, 64 bytes are enough for 7 LEDs. The strip also has no wire that says who
is meant, so it would take the bytes of every other device on the bus as its own.

So the strip gets a kind of connection of its own, `type = "bit-output"`, which takes the whole output. The driver
gives it the times of a 0 and a 1 and three bytes for each LED, and the output makes the pulses. 300 LEDs then take
912 bytes of RAM. A frame takes 9 to 10 ms.

The ESP32 can do that with SPI and DMA, or with the RMT. All eight channels of the RMT are given to pulse inputs and
1-Wire today, so a strip would take those of one 1-Wire bus. Which one is better has to be measured, also beside the
radio. It has to work before the driver of the strip.

## How a program asks for an ability

```rust
use auris::device::{light_sensor::v1::LightSensor, wait};

fn show(cx: &ThreadCx, mut room: impl LightSensor) -> ! {
    loop {
        match wait(room.measure_light()) {
            Ok(light) => println!("{} mlx, {:?}", light.value.millilux, light.quality),
            Err(error) => println!("no light value: {error:?}"),
        }
        cx.sleep(Duration::from_millis(1000));
    }
}

show(&cx, board.room.in_thread(&cx))
```

`in_thread` gives only what the class has. The type of the driver is hidden, so the program cannot come to depend on
the part by accident. `part_in_thread` gives the driver itself, for the rare program that needs it. The name says what
is lost.

With a part that cannot do what the program needs, this is what the trial printed, a little shortened:

```text
error[E0277]: `impl Light + Dim` has no colour
2 | run(b.lamp.in_thread(cx))
  |     ^^^^^^^^^^^^^^^^^^^^ this program needs a colour
  = note: choose a driver in the board file that provides `light.color.v1`
```

There is no question at run time, and no `dyn`. **Several sensors in one list** do not work with `in_thread`, not even
two equal ones, because Rust sees two hidden types. Two equal ones work with `part_in_thread`. For unlike ones, the
program needs an `enum`, or a function that it calls with each.

## The board file

Before and after another sensor is put in:

```toml
[devices.room]                      [devices.room]
class = "sensor.light.v1"           class = "sensor.light.v1"
driver = "auris-bh1750"             driver = "auris-veml7700"
bind = { bus = "i2c0" }             bind = { bus = "i2c0" }
address = 0x23                      address = 0x10
resolution = "half-lux"             gain = "quarter"
                                    exposure_ms = 200
```

`class` is new and says what the place needs. Without it, the program gets everything that the driver provides. The
person adds the package once with `auris add auris-veml7700`.

All mistakes of a device are reported at once. If only the name of the driver is changed, the trial says:

```text
room.toml:18: auris-veml7700 has no setting resolution
room.toml:17: HW-008: auris-veml7700 cannot have the address 0x23, only: 0x10
room.toml:15: the options of auris-veml7700 are:
    gain = eighth, quarter, one, two; eighth if it is missing
    exposure_ms = 25, 50, 100, 200, 400, 800; 100 if it is missing
```

And for a driver that is missing, or of another kind:

```text
room.toml:15: HW-008: the project has no driver auris-bh1750. Add it with `auris add auris-bh1750`. It has: ...
room.toml:15: room has to be sensor.distance.v1, but auris-bh1750 provides only: sensor.light.v1, ...
```

## A driver from the registry

Its `Cargo.toml` says everything that the board file needs. New are `adi = 2`, `device`, `addresses` and `options`:

```toml
[package.metadata.auris]
schema = 1
kind = "driver"
adi = 2
device = "Veml7700"             # the name of the Rust type
provides = ["sensor.light.v1", "sensor.light.continuous.v1"]
stack_bytes = 0                 # measured before it is published
heap = false

[package.metadata.auris.bind.bus]
type = "i2c"
addresses = [0x10]

[package.metadata.auris.options.gain]
type = "choice"                 # or "flag", "number" or "size"
values = ["eighth", "quarter", "one", "two"]
default = "eighth"

[package.metadata.auris.options.exposure_ms]
type = "number"                 # with min and max, or one_of
one_of = [25, 50, 100, 200, 400, 800]
default = 100
```

An option without a default has to be in the board file.

**Rules of `adi = 2`.** The board module writes one call, so each driver has the same shape:

```rust
::auris_veml7700::Veml7700::new(
    ::auris_veml7700::Bind { bus },
    clock,
    ::auris_veml7700::Options { address: 0x10, gain: ::auris_veml7700::Gain::Quarter, exposure_ms: 200 },
)
```

- The type is `Device<bindings, clock, sizes>`, with the bindings and the sizes in the order of its `Cargo.toml`. An RGB
  LED is `RgbLed<Red, Green, Blue, T>`, and a strip `Ws2812<Data, T, 60>`.
- **A size is an option of the type `"size"`,** such as the number of LEDs. Without a heap it has to be part of the
  type, so it is not in `Options`. It has `min` and `max`.
- The clock has `DelayNs` of `embedded-hal-async`, and `auris_device::Clock` with `fn now(&self) -> Time`. Every driver
  takes it, also one that does not need it.
- A number is a `u32`, a flag a `bool`, a choice an `enum` with the name of the option. `new` does nothing on the bus.
- `bind` also gets the types `"pwm"` and `"bit-output"`. A binding cannot be optional yet.
- No name may be a word of Rust, such as `type` or `self`. Nothing but letters, digits and `_` gets through, never a
  path.
- `auris publish` writes a small board module for the driver and compiles it. So a mistake shows up at its author.

Packages with `adi = 1` still build, but a board file cannot name them.

**What runs on the computer:** nothing of the driver. Its `Cargo.toml` is read as text, and Rust code is written from
it. A build script is another matter, with the [rules that
exist](../docs/packages.md#packages-that-run-code-on-your-computer).

**Where the package is.** `auris build` knows it from Cargo already. The macro `board!` does not, and it also runs in an
editor. It can ask with `cargo metadata --offline --locked`, which runs nothing of a package and took 0.2 s in an Auris
project. An editor was not tried. A project without a driver from outside does not ask.

**What is checked, and where:**

| What | Where |
|---|---|
| `class` is in `provides`, or Auris can make it from that | `auris build` and `auris board check`, before anything is compiled |
| Auris knows at least one name in `provides` | The same. Otherwise: "Update Auris". Other names that it does not know are left out |
| The driver really has what it provides | The compiler, because `in_thread` returns all of these traits |
| The program needs an ability | The compiler, as above |

**Which drivers can be outside the repository.** Only those for pins, PWM, I2C and SPI have a trait in `embedded-hal`,
and `bit-output` gets one in `auris-device`. A driver that needs the ADC, a pulse input or 1-Wire (AD-043, AD-064) has to
stay in the repository of Auris, until `auris-device` also has a small trait for that connection. Each comes with the
first class that needs it.

## Where the traits live

**One crate, `auris-device`,** with a module for each class. What a program does not use takes no flash. Its licence is
MIT or Apache-2.0, not the MPL of the system, because everybody who writes a driver depends on it. `LICENSING.md` gets a
line for it.

### It must exist only once in a program

Auris comes from Git today, and a driver from the registry. If each brings its own copy of `auris-device`, they are two
different crates for Rust. The driver then "does not implement" the trait, although it does. This was tried:

| Way | Result |
|---|---|
| In the repository of Auris, and a copy in the registry | Does not compile: two copies |
| The same, with one entry in the project's `Cargo.toml` | Works |
| The entry has another tag than `auris` | Does not compile: two copies |
| Auris itself takes it from the registry | Works, but nobody can use Auris without the settings of the registry |

The entry replaces the copy of the registry with the one of Auris:

```toml
[patch."sparse+https://pkg.auris.knoxpo.com/index/"]
auris-device = { git = "https://github.com/knoxpo/auris-micro-os", tag = "..." }
```

- `auris new` writes it, and `auris add` adds it, with the address of the person's registry, when a driver needs it and
  the project does not have it.
- `auris build` first compares its tag with that of `auris`, and names the line to change. Only if the tags are the same
  and there are still two copies does a driver need a newer Auris. Then it says "Update Auris".

Later, with `auris-device` on crates.io, all take the same one and the entry goes away. That was not tried.

`auris publish` refuses the names of Auris itself. `auris-device` is the one exception there. `auris add` and
`auris build` refuse a copy from a registry before they compare names, with what to do about it.

### Versions

A published package cannot be changed, so `sensor.light.v1` never changes. A new ability is a new trait. If a class
really has to change:

1. `auris-device` 1.1 gets `light_sensor::v2` beside `v1`. `v1` stays for good.
2. **A new driver has both** and lists both in `provides`. So it works in an old program and with an old board file.
   `auris publish` refuses `v2` without `v1`.
3. **An old driver works in a new program** with `class = "sensor.light.v2"`. The board module puts `FromV1` around it,
   which passes on everything else that the driver has. If `v1` cannot do it, the driver needs a new version.

All four pairs ran through the board file in the trial, with a made-up `v2` and with the extra `ContinuousLight` of
version 1. A driver for `v2` needs `auris-device` 1.1, so an old Auris has to be updated for it.

**`auris-device` 2.0 must never come**, because then all drivers of the registry are for the other copy. So the first
version has to be tried with several real parts before it is published.

## What it costs

ESP32, built as a release at opt-level `s`. The flash is all that a program loads. Each program does the same with one
device. "Direct" is the driver `auris-bh1750` as it is on its branch today, called without a class. No program
reserves more RAM through a class.

| | Micro, flash | Nano, flash |
|---|---|---|
| **BH1750**, only the bytes on the bus, by hand | 53,068 | 48,768 |
| Direct | +56 | +52 |
| Through the class | **+320** | **+328** |
| **LED** with `Light` of today, direct | 42,400 | 38,092 |
| `Light` of today, with the trait on it | +0 | +0 |
| A new driver for a pin, through the class | +36 | +36 |
| **PWM output**, direct | 42,512 | 38,228 |
| Through `Dim` | +184 | +168 |
| Three PWM outputs, through `Color` | +428 | +412 |

In the same place as the BH1750, the trial's driver for VEML7700 takes 1,660 bytes more than the bytes by hand, and that
for OPT3001 808.

One measurement in the emulator, with a bus and a delay that do nothing, took 192 instructions through the class and 103
without it. That is nothing beside the 180 ms of the real one. The stack of its thread went from 352 to 464 bytes. An LED
took 13 instructions both ways.

An earlier trial had a second driver only for threads. It saved 200 bytes, but each driver would exist twice.

Nothing was measured on a real board. The emulator does not show real times.

## Several values, and the next classes

A part that measures temperature and humidity (AD-045) gets both from one measurement. With a class for each, a program
that wants both would measure twice, and the values would be of two moments. So there are three traits, and the driver
provides all of them:

- `sensor.temperature.v1` with `measure_temperature`, and `sensor.humidity.v1` with `measure_humidity`.
- `sensor.climate.v1` with `measure_climate`, which gives both values of one moment from one measurement.

A light sensor that also measures colour gets the same treatment. How two threads share one part stays open.

`sensor.distance.v1` has `measure_distance`. A button waits for an event instead. A motor needs more thought: what was
wanted, what was accepted and what was measured are three things, and it needs a safe state. It gets its own proposal.

**To add a class:** the value with its unit, one trait with at most four methods, a trait for each extra ability, a
simulated device, tests that every driver has to pass, and two unlike parts before the version is final.

## The drivers that exist

| Driver | Class | What changes |
|---|---|---|
| `auris-gpio-led`, `auris-mock-indicator` | `light.v1` | The trait on today's type. It took no flash in the trial |
| `auris-pwm`, part of the system | None | It stays a plain output. New drivers for lights use it |
| `auris-ds18b20` | `sensor.temperature.v1` | The trait on today's type. It keeps blocking its thread for up to 750 ms, so it is not for a task yet |
| `auris-vl53l0x` | `sensor.distance.v1` | The same |
| `auris-adc-voltage`, `auris-gpio-button` | `sensor.voltage.v1`, `button.v1` | Later |
| `auris-bh1750`, not published yet | `sensor.light.v1` and its extra | It gets the class **before** its first version is published |

Their errors in the common type:

| Today | Common |
|---|---|
| DS18B20: `Bus`, `WrongDevice`, `Timeout` | `NoAnswer`, `Bus` or `Damaged`, `WrongDevice`, `Timeout` |
| DS18B20: `NoPower`, `Restarted` | The same names |
| VL53L0X: `WrongModel(number)`, `NotReady` | `WrongDevice`, `Fault` |
| VL53L0X: `NoDistance(reason)` | `NoValue(reason)`. A number that only the maker knows becomes `Unclear`, and a fault of its light source `Fault` |

The number of the wrong model, and `signal` and `ambient` of the distance, are only in `part_in_thread`.

**Programs that exist go on without a change.** `board.light.set(true)` stays. The same field also gets
`in_thread(&cx)`, so a program can change to the class when it wants.

## Tests and simulated devices

`auris-device` with the feature `simulated`, only for tests on the computer:

- **`SimulatedLightSensor`** gives one prepared answer after the other, also errors. **`SimulatedLight`** keeps what it
  was told, and fails if the test wants that. Both have all extras of their class.
- **`check::light_sensor`, `check::light` and so on** are the tests that every driver of a class has to pass: nothing is
  known before the first call, full brightness at the start, the smallest brightness is not dark, a value is new, and
  everything works again after an error.

## Steps

| Step | Work | Done when |
|---|---|---|
| 1 | `auris-device` with both light classes, simulated devices and common tests, and `auris::device`. The traits on today's `Light` and `Indicator` | One program for `Light` runs with an LED on a pin and with a new driver for one on PWM, on the computer. `hello` and `buttons` stay the same to the byte |
| 2 | `adi = 2` in `tools/board`, `auris build`, `auris board check` and `board!`. First, `adi` is read before unknown settings, so that an old Auris names the real reason. **That small change should be in the first preview** | A board file names a driver that is not in the list in `tools/board`. Each refusal has a test. All four pairs of versions run through a board file |
| 3 | `auris-bh1750` with the class, and a driver for VEML7700 | The same program file runs in the emulator with both, and only the board file and the dependency differ |
| 4 | `auris-device` in `auris publish`, `add` and `build`, and the entry in `Cargo.toml` | `scripts/registry_test.sh` publishes the crate and both drivers in its own registry, changes the sensor in a project, and runs both images. A wrong tag and a second copy are refused with a clear message |
| 5 | An RGB LED on PWM. The output without pauses, and then the strip | The times of 300 LEDs on the wire are inside the datasheet, read back inside the ESP32, also beside the radio. One program for `Light` runs with the strip as one light |
| 6 | Both light sensors and all lights with real parts | A person sees each light do what the program says. Both sensors are compared with a lux meter in the dark, in a room and in daylight, and the longest exposure of the VEML7700 is measured. Until then, every page says "only simulated" |
| 7 | Temperature, humidity and distance | `auris-ds18b20` and `auris-vl53l0x` have their class, and all programs of today build without a change |

Version 1.0 of the crate is published only after step 6. Until then it can change, and so can the drivers.

### Step 1 as built

Later, `auris-mock-indicator` moved to `testing/`, and `Indicator` is no longer in the `auris` package.

`crates/device`, the feature `simulated`, `auris::device`, the traits on `Light` and `Indicator` with `in_thread`, and the
driver `drivers/pwm-led`. The test `crates/auris/tests/devices.rs` runs one program with an LED on a pin, the indicator
and an LED on PWM. `hello` and `buttons` are the same to the byte as before. One
program for each kind of light also ran in the emulator, where every order was accepted. **All of it is only simulated.**

The common tests were tried with drivers that break one rule on purpose, 16 kinds of faults for a light, 4 for a row of
lights and 12 for a light sensor. They found every one.

Flash on the ESP32, from programs that turn one light on and off, or also change its brightness. "Direct" and "class"
differ only in the calls. No program reserves more RAM through the class.

| | Micro, direct | Class | Nano, direct | Class |
|---|---|---|---|---|
| `Light` of today, through its trait | 42,564 | +0 | 38,268 | +0 |
| The same with `in_thread` | 42,564 | +16 | 38,268 | +16 |
| `auris-pwm-led`, on and off | 42,596 | +72 | 38,308 | +72 |
| `auris-pwm-led` with `Dim` | 42,648 | +92 | 38,360 | +80 |

These cannot be compared with the table [above](#what-it-costs): there the direct calls stood in `main`, and here they are
in a function of their own, as the ones through the class are.

Building showed some details that this page did not have, or had wrong. No decision changes with them:

- A part on I2C that answers to its address and then refuses a byte is `Bus`. Only a part that does not answer to its
  address is `NoAnswer`.
- `in_thread` takes `&mut self`, so the program lends the device and has it again afterwards.
- Before the first `turn`, `set_brightness` and `set_color` are only kept and send nothing. Otherwise they would have to
  guess whether the light is on.
- `is_on` of today's `Light` still says what was set last, also after an error. Only `is_on` of the trait is `None` then.
  Both have the same name, and the one of the type wins in `board.light.is_on()`.
- `Lights::write` refuses lights that are not there with `Unsupported`, and then changes nothing.
- A check takes three functions about the simulated part: one makes a new driver, one makes the part fail, and one says
  what comes out of it or what falls on it.
- `Wanted` holds what the program wanted and what was accepted, so that not every driver does it by itself.
- `auris-pwm-led` has no `[package.metadata.auris]` yet, because the tools of today refuse `adi = 2`. So no board file can
  name it before step 2, and a program makes it itself.

### Step 2 as built

`adi = 2` in `tools/board`, so that `auris build`, `auris board check` and `board!` make the driver of a package that
the project names. The tests are in `tools/board/tests`, and `scripts/project_test.sh` does the same in a real project.
`AsOne` is put around a strip or a bank. There is no second version of any class yet, so `FromV1` is only in the tests,
with a made-up `v2` of the light sensor. **All of it is only simulated.** Programs for the ESP32 were built and
measured, and not run on a board.

The tests were tried with 33 rules broken on purpose, one at a time. Each made a test fail.

Flash on the ESP32, each against a direct call in the same place. No program reserves more RAM.

| | Micro | Nano |
|---|---|---|
| `auris-pwm-led` from the board file, on and off | 0 bytes | 4 bytes less |
| The same with a brightness | +92 | +80 |
| A made-up light sensor on I2C from the board file | +92 | +68 |

Building showed some details. No decision changes with them:

- The clock stands after the bindings and before the sizes in the type of a driver, in the order of the call.
- Version 2 of the driver interface has no `optional`, `interrupt` or `exclusive` yet, and one I2C bus at most.
- `auris publish` does not write and compile the board module of a driver yet. That is left for step 4, with the other
  work on `auris publish`.
- `in_sleep`, which came later with deep sleep, is not a setting of a device with a driver from a package. Such an output
  goes off in deep sleep.
- The small change that reads `adi` first is also a commit of its own, on the branch `feature/adi-first`, for the first
  preview.

### Step 3 as built

`auris-bh1750` and `auris-veml7700`, both 0.1.0, in `examples/packages`, and one program, `examples/light.rs`. **All of
it is only simulated.** The program ran with both drivers in the emulator, from two examples that differ only in the board
file and the driver, and the same way in a project made by `auris new`. The emulator has no sensor, so every measurement
there ended in the error `Bus`. No value of light came out of the emulator. The values were checked on the computer, with
sensors simulated from the same documents as the drivers. 20 rules of the BH1750 driver and 30 of the VEML7700 driver
were broken on purpose, one at a time, and each made a test fail. Two of them only after a better test.

Flash on the ESP32, of a whole program that reads one value and prints it. "By hand" is the same transfers in the program,
without a driver. No program reserves more RAM.

| | Micro | Nano |
|---|---|---|
| BH1750 by hand | 52,140 | 47,888 |
| The first driver, called directly. It does not set the measurement time | -68 | -64 |
| `auris-bh1750` through the board file and the class | +604 | +620 |
| VEML7700 by hand | 52,228 | 47,976 |
| `auris-veml7700` through the board file and the class | +2,132 | +2,144 |

More than the trial [above](#what-it-costs): its driver for the VEML7700 took 1,660 bytes, and did not look at who
answers, at its power saving mode or at whether it lost its power.

Building added these details. No decision changes with them:

- The VEML7700 has a number for what it is, so its driver says `WrongDevice`. It reads its settings back before a value,
  and says `Restarted` if the sensor forgot them. It turns the power saving modes off, which would make a value come later.
- A setting that the part cannot have, in a program that makes the driver itself, is `Unsupported`.
- The packages take `auris-device` from its folder in the repository, and are not in the workspace.

Changed after a review, and the BH1750 sizes above were measured again:

- A BH1750 that lost its power answers 0 and stays shut down. So after a dark value of a continuous measurement, the
  driver sends the command again.
- The BH1750 keeps its measurement time while it has power. So the driver sets it before each command.
- `stop_light` of the VEML7700 driver looks who answers, too, before it writes.

### Step 4 as built

`auris publish` takes `auris-device` and compiles the call of a board module for each driver. `auris new` and `auris add`
write the entry, and `auris build` checks it. `scripts/registry_test.sh` publishes `auris-device` and both light sensor
drivers into a registry of its own, on one computer, builds `examples/light.rs` with one sensor and then with the other,
and runs both images in the emulator. **The sensors are only simulated,** and nothing was published to the real registry.
A project with `auris` from a release tag was not tried: the tag in the entry was checked in unit tests.

The program with the driver from the registry was as large as with the driver from its folder, to the byte, in Micro
and in Nano, and as large as when it takes the driver's own type with `part_in_thread`:

| `examples/light.rs` | Micro | Nano |
|---|---|---|
| With `auris-bh1750` | 54,080 | 49,824 |
| With `auris-veml7700` | 55,808 | 51,536 |

These two rows were measured again after the review, with the drivers from their folders only.

Building added these details. No decision changes with them:

- A `[patch]` that nothing uses gives no warning and nothing in `Cargo.lock`, so `auris new` can always write it.
- `auris-device` has its own version, 0.1.0. A requirement such as `0.1` does not take the preview version of Auris.
- The drivers in this repository name the registry with `registry-index`. With `registry`, every build of the
  repository would need the settings for Cargo. Cargo's documentation does not describe `registry-index`: it is what
  Cargo itself writes into a published package.
- `auris-device` is a package of the kind `library` for this purpose.
- `auris publish` compiles the board module with the `Cargo.lock` of the driver, so that it takes no newer versions.
- `auris add` writes no entry into a project whose Auris has no `auris-device`, because Cargo refuses it there.

### Step 5, the RGB light as built

`auris-rgb-led`, on three PWM outputs with one frequency. It passes the common tests for a light, a brightness and a
colour, with each of its outputs broken in turn, and a board file can name it. **It is only simulated.** The ESP32 program
was built, and not run.

- The three outputs change one after the other, so for a moment there can be a colour in between.
- Nothing corrects that the parts of an LED are not equally bright.

### Step 5, the strip as built

`auris-ws2812`, and for it the connection `bit-output` with the trait `BitOutput` of `auris-device`. The driver
passes the common tests for a strip. On the ESP32, all bits for 300 LEDs were
[read back from the pin](../benchmarks/led-strip-esp32.txt) inside the datasheet, also beside the radio and while flash is
erased. `examples/lamp.rs` ran there with an LED on a pin, one on PWM and a strip as one light. **No real strip was
connected.**

- **The output is I2S1 with DMA,** and not SPI or the RMT as thought above. The RMT would have taken channels from pulse
  inputs and 1-Wire, and the SPI driver has pauses. Nothing else in Auris uses the I2S. So decision 12 is not needed: a
  board can have both 1-Wire buses and a strip.
- A ring of 480 bytes is filled by an interrupt, which runs from RAM, also while flash is written. If it comes more than
  520 us late, the frame ends with an error, the line rests, and the next call sends everything again.
- The bytes of the driver are sent as they are, so 300 LEDs take 900 bytes and the ring.
- **Two datasheets of the WS2812B disagree about the times,** and no time fits both. The option `timing` chooses.
- In an async task, the other tasks of the same thread wait during a frame.

### Step 7 as built

Four classes in `auris-device`: `sensor.temperature.v1`, `sensor.humidity.v1`, `sensor.climate.v1` and
`sensor.distance.v1`, each with one trait of two methods, a simulated device and a common test. `auris-ds18b20` and
`auris-vl53l0x` have their class, and the example in C, `auris-sht3x`, has the other three. **All of it is only
simulated.** No board and no real part was used.

The programs of today were built before and after, without a change in them. `hello`, `bench` and `c-driver-test` are the
same to the byte. `board-test` and `pulse-test`, which use the two sensors, have the same size.

The common tests were tried with sensors that break one rule on purpose: an old value, an error given as a value, a time
that stands still, no minus sign, the humidity of the measurement before, and a number where nothing is there. They found
every one. A review then found rules that no common test looked at. They were added, each with a sensor that breaks it:
an old value after an error, the two ends of a range, and both values of a climate from one moment.

Building added these details. No decision changes with them:

- A driver of version 1 gets the clock with each call, and a class has no place for it. So the class is on
  `WithClock`, which `with_clock` makes of today's type. `in_thread` of the board module does that.
- `in_thread` of the DS18B20 takes the 1-Wire bus only while it measures, because nobody else can use the bus meanwhile.
  It is for the only sensor on a bus. With several, a program still uses `measure_at`.
- At both ends of its range, a temperature is `AtMost` or `AtLeast`. Humidity has no such ends, because air can be as dry
  and as humid as that. So `measure_climate` gives a `Climate` with two readings, each with its own quality, and not one
  reading with both values.
- A DS18B20 a little beyond its range is at the end of the range for the class. `measure` still says `WrongDevice` there.
- The common tests take their values from the limits of the part, so a part with a small range can pass them too.
- `sensor.distance.v1`, `sensor.humidity.v1` and `sensor.climate.v1` have only one part each. A second, unlike part is
  needed before their version is final.
- What the class costs in flash was not measured.

## Open decisions

All twelve were decided on 29 December 2026, each as recommended here.

| | Question | Recommendation |
|---|---|---|
| 1 | Should all kinds of devices share one package of rules, `auris-device`, under a free licence (MIT or Apache-2.0) that also lets closed products use it? | Yes. One package is easier to keep in step than one for each kind |
| 2 | Where do people get this package? | It lives in the Auris repository, with a copy in our registry. A line in each project joins the two, and `auris` writes it. Later it moves to crates.io, the public place for Rust packages. Reserve the name there early |
| 3 | May drivers be published before somebody tried them with the real part? | Yes, but numbered 0.x and marked "only simulated". The price: when the rules change from 0.1 to 0.2, every driver for 0.1 needs a new version |
| 4 | Drivers can be written so that other work goes on while they wait. That costs about 200 bytes for each sensor. Should every driver be like that? | Yes. One driver then fits both kinds of programs |
| 5 | Should all drivers report problems with the same short list of reasons? Some detail is lost | Yes. Otherwise a program has to change with the part after all |
| 6 | Should a program be kept from seeing which part it has? | Yes, with a clearly named way around it |
| 7 | While it builds, Auris has to ask Cargo where a driver is. That takes about 0.2 s, only in projects with drivers from outside. Is that fine? | Yes. The other way is a file that can be out of date in an editor |
| 8 | Does the board file have to say what kind of device it expects? | No, but every example does. The mistakes are easier to understand then |
| 9 | Is 50 % brightness half of the light, or what looks like half to the eye? | Half of the light. A function beside it does the other |
| 10 | After a restart, a strip can still be lit. Should Auris turn such lights off by itself at the start? | No. The program decides with its first call. Otherwise a lamp goes dark for a moment at every restart |
| 11 | May a program change the measuring range that the person chose in the board file? | Not in the first version. It can be added later without breaking anything |
| 12 | On the ESP32, a strip may need the hardware of the second 1-Wire bus. May a board then have only one of the two? | Yes, if the measurement in step 5 shows that this way is better. The board file refuses both together |

## What was tried

On 29 December 2026 on a Mac, outside this repository, with Rust 1.100.1 and the pinned compiler for the ESP32. The code
was thrown together for this page. After a review the traits were changed, and this ran again with the new ones:

- **The same program file with three sensors,** BH1750, VEML7700 and OPT3001, in the emulator. A program read the metadata
  and the board file, and wrote the board module. Only the board file changed. At 300 lx they said 300,000, 307,754 and
  300,000 mlx. The second one is higher because of the maker's formula, which already adds 2.6 % there.
- **The same program with five lights** on the computer, all from board files: an LED on a pin, one on PWM, an RGB LED, a
  strip and a PCA9685.
- **Fourteen tests** on the computer: the common tests with every sensor and light, 0, 3 and 4 counts in the dark, a
  VEML7700 that is 30 % slower, its correction against the formula, two versions of a class, a device that is lent, two
  equal sensors in a list, and two values from one measurement.
- **Both kinds of waiting** in the emulator. In 541 ms of measuring, another task of the same thread ran 54 times.
- **Wrong board files,** a missing ability, a false `provides`, an old Auris with a new driver, and words of Rust as names.
  All were refused, with the messages above.
- **Two copies of the crate:** the entry with a wrong tag, and a driver that is too new, with a small registry and a Git
  repository made for it.
- The crate and all drivers of the trial also build for RISC-V. They did not run there.

Only the first trial had the other rows of the table about copies, the question to Cargo from a macro, and its 0.2 s.

What it does not show: the registers and times of VEML7700 and OPT3001 were compared with their datasheets, but the
simulated parts come from the same reading. So a misunderstanding would not show. The strip was only compared with its
bytes and with the times in two datasheets, and **no output for it exists yet**. The trial had a generator of its own, not
the one in `tools/board`. Nothing ran on an ESP32.
