# Packages

An Auris package is an ordinary Cargo crate. Cargo finds it, picks its version and writes
`Cargo.lock`. What Cargo does not know stands in `[package.metadata.auris]` of the package's own
`Cargo.toml`, and `auris build` checks it.

```toml
[package]
name = "pressure"
version = "1.0.0"
edition = "2024"

[package.metadata.auris]
schema = 1                      # version of this format
kind = "driver"
adi = 1                         # version of the driver interface. A board file needs 2
chips = ["esp32"]               # optional
profiles = ["micro"]            # optional
uses = ["clock.v1"]             # optional
stack_bytes = 200
buffer_bytes = 16               # optional
heap = false
c_code = false                  # optional

[package.metadata.auris.bind.bus]
type = "i2c"

[package.metadata.auris.bind.ready]
type = "gpio-input"
interrupt = true                # optional
optional = true                 # optional
```

A crate without this table is just a crate. Nothing here is checked for it, so any crate from
elsewhere still works.

## Settings

| Setting | For | Holds |
|---|---|---|
| `schema` | All, required | `1` |
| `kind` | All, required | `"driver"`, `"service"`, `"library"` or `"board"`. The kinds `protocol`, `template` and `tool` are planned |
| `target` | Board, required | The name of a file in [targets/](../targets), as in a [board file](board-files.md) |
| `chips` | All but a board | Such as `"esp32"`, the `chip` of a target. Leave it out if the package works on every chip. It may name chips that Auris does not support |
| `profiles` | All | `"nano"`, `"lite"`, `"micro"`, `"micro-plus"` or `"edge"`. Leave it out if the package works with every profile |
| `provides`, `uses` | All but a board | [Interfaces](#interfaces) |
| `adi` | Driver, required | `1` or `2`, the version of the rules between Auris and a driver. A board file can name a driver of [version 2](#drivers-for-board-files) |
| `device`, `options` | Driver of version 2 | [The name of its type and its options](#drivers-for-board-files) |
| `bind` | Driver, required | [What it is connected to](#bindings), one table for each pin or bus |
| `stack_bytes` | Driver, required | The most stack that its own functions take, without the pin or the bus below them |
| `buffer_bytes` | Driver | Its buffers for data that it sends or receives. Leave it out if it has none |
| `heap` | Driver, required | Whether it needs one |
| `c_code` | All but a board | `true` if it contains [C code](c-drivers.md) or a finished library. Then its page has to say that this shares the memory of the firmware and can corrupt it |

## Bindings

Each table `[package.metadata.auris.bind.<name>]` is one pin or bus. The name is the one that a
[board file](board-files.md) uses in `bind` for the driver. `type` is required:

| `type` | Is |
|---|---|
| `"gpio-input"` | A pin that is read |
| `"gpio-output"` | A pin that is driven |
| `"analog-input"` | A pin whose voltage is measured |
| `"i2c"` | An I2C bus |
| `"one-wire"` | A 1-Wire bus |
| `"uart"` | A serial line, UART1 or UART2 |
| `"pwm"` | A pin with PWM. Only in [version 2](#drivers-for-board-files) |

These are `false` if they are left out:

| Setting | For | Means |
|---|---|---|
| `optional` | All | The driver also works without it |
| `interrupt` | `gpio-input` | A change of the pin has to wake the driver |
| `exclusive` | `i2c`, `uart`, `one-wire` | No other device may use the bus |

## Interfaces

A device interface is a small trait with a version, such as `motor.telemetry.v1`. `provides` lists
those that a package has, and `uses` those that it calls. If a package uses `clock.v2` and the project
has only `clock.v1`, the build stops. If no package provides it at all, the build goes on, because the
program itself may do that.

Auris has the first ones for lights and for sensors of light, temperature, humidity and distance, in `crates/device`. A light on a pin,
`auris-gpio-led`, provides `light.v1`. [Kinds of devices](../apps/docs/content/docs/drivers/device-classes.md)
lists them all. A board file asks for one with `class`.

## Drivers for board files

A [board file](board-files.md#drivers-from-packages) can name the driver of a package, if the driver says `adi = 2`.
Its `Cargo.toml` then holds all that the board file needs:

```toml
[package.metadata.auris]
schema = 1
kind = "driver"
adi = 2
device = "Veml7700"             # the name of the Rust type
provides = ["sensor.light.v1"]  # at least one
stack_bytes = 200
heap = false

[package.metadata.auris.bind.bus]
type = "i2c"
addresses = [0x10]              # those that the part can have

[package.metadata.auris.options.gain]
type = "choice"
values = ["eighth", "quarter", "one", "two"]
default = "eighth"

[package.metadata.auris.options.exposure_ms]
type = "number"
one_of = [25, 50, 100, 200, 400, 800]
default = 100
```

| `type` of an option | Holds | In Rust |
|---|---|---|
| `"flag"` | `default`, `false` if it is left out | `bool` |
| `"choice"` | `values`, such as `"half-lux"`, and `default` | An `enum` with the name of the option in the package, such as `Gain::HalfLux` |
| `"number"` | `min` and `max`, or `one_of`, and `default` | `u32` |
| `"size"` | `min`, `max` and `default` | A number in the type of the driver, such as a number of LEDs |

An option without a `default` has to be in the board file. A `flag` without one is `false`.

The board module writes the same call for every driver:

```rust
::auris_veml7700::Veml7700::new(
    ::auris_veml7700::Bind { bus },
    clock,
    ::auris_veml7700::Options { address: 0x10, gain: ::auris_veml7700::Gain::Eighth, exposure_ms: 100 },
)
```

- The type is `Veml7700<bus, clock>`: the bindings and then the clock, in the order of the `Cargo.toml`, and after them
  the sizes. An RGB LED is `RgbLed<Red, Green, Blue, Clock>`.
- `Bind` has one field for each binding. `Options` has one field for each option that is no size, and `address` for a
  driver on I2C.
- The clock has `DelayNs` of `embedded-hal-async`, and `Clock` of `auris-device`. Every driver takes it.
- A binding has the trait of `embedded-hal`, and on I2C that of `embedded-hal-async`. `new` does nothing on the bus.
- The types of a binding are `gpio-input`, `gpio-output`, `pwm`, `i2c` and `bit-output`, at most one `i2c`. `bit-output` has
  the trait `BitOutput` of `auris-device`, for a strip of LEDs, and the ESP32 has one. `spi` is planned. A driver that needs the ADC, a pulse input, 1-Wire or a UART has to be part of Auris. `optional`, `interrupt`
  and `exclusive` do not work yet.
- Names of bindings and options are small letters, digits and `_`, and no word of Rust. An option cannot be named
  `driver`, `class`, `bind`, `address`, `pull`, `active_low` or `frequency_hz`.

[`drivers/pwm-led`](../drivers/pwm-led) is an example. [`auris publish`](../apps/docs/content/docs/cli/publish.md) writes
the call of a board module for a driver and compiles it, so a mistake in the type or in `new` shows up at its author.

## Checks

`auris build` checks every package in the program, also those that another package brings, but not
those for tests and build scripts only. It does so before Cargo compiles anything or runs a build
script. A message names the file, the line and the reason:

```text
/projects/pressure/Cargo.toml:11: HW-008: the package pressure does not support the profile micro of this project, only: edge
```

These are refused:

- An unknown setting, a missing one, or a wrong value. Also a kind, a target, a profile, a type of
  binding or a version of the driver interface that this version of Auris does not know.
- A package that does not support the chip or the profile of the project, or a board for another
  target. That is HW-008, as for a [board file](board-files.md#checks).
- A driver that needs a bus or an analog input that the target does not have. That is HW-008 too.
- A package that uses another version of an interface than the project has.
- A package with C code, if the C compiler is missing.

One more is refused after Cargo has compiled everything, because only then it shows: a package whose build
script links C code or a finished library, without `c_code = true`.

All wrong packages are reported at once, one problem for each. With `--json` they are in `problems`.

## The packages of Auris

The nine packages in [drivers/](../drivers) have this metadata. Six are of version 1. `auris-pwm-led`, `auris-rgb-led` and `auris-ws2812` are of version 2. They name no chip and no profile,
because their code knows none. `bind` of the six has to be the same as in the
[list of drivers](../tools/board/src/drivers.rs) that board files use, and a test compares the two.

Their `stack_bytes` were measured on 28 December 2026, and those of `auris-ds18b20` one day later,
in one small program for the ESP32, built with the settings of a release, by adding up the stack of
each function in the machine code. Pins, bus and delay were empty functions outside the count.
Another program can differ a little, because the compiler puts functions together in other ways. The 32 bytes of
`auris-pwm-led` were read on 30 December 2026 from the machine code of a program that uses it through the board file, and
the 80 bytes of `auris-rgb-led` in the same way on 2 January 2027. Those of `auris-ws2812` are the whole stack of a
function that uses it, without the 180 bytes for the 60 LEDs.

## Not checked yet

- What a driver says about its stack, buffers and heap. The [build report](build-report.md) measures
  the stacks and memory of the finished program.
- `interrupt` and `exclusive`. A board file cannot name a driver that has them yet, so there is nothing to
  compare them with.
- Whether a package really has the interfaces that it names.
- Anything, with plain `cargo build`. Only `auris build` reads the metadata.

## Packages that run code on your computer

A package can have a build script or macros. Cargo runs both on your computer, so look at a package
before you use it. `auris add` shows which new packages have them, and asks before it adds them. A build
never asks. But a project can refuse all of them, with one line in `auris.toml` above `[app]`:

```toml
schema = 1
build_scripts = "refuse"
```

`auris build` then stops before it compiles anything, and names each such package that this build needs and
who uses it. It says nothing about packages only for tests or for other programs. The
project itself may still have a build script, and so may what Auris brings. Drivers in C need a build
script, so they are refused too. **`cargo build`, `cargo test` and editors do not know this setting.**

`auris build` also refuses a package from crates.io that has a name of your
[private registry](../proposals/private-registry.md#auris-build), and one from Git if the project does not
name its address.

## A package with C code

[auris-sht3x](../examples/packages/sht3x) is an example outside of these six: a driver in C for a
temperature and humidity sensor. **C code shares the memory of the firmware and can corrupt it.** The
[page about C](c-drivers.md) says how such a package has to look.

A board file can name this one only after it is made for version 2 of the driver interface. Until then, a program uses it
through `auris-i2c-device`, as [board files](board-files.md#any-other-device-on-a-bus) show.

## Two light sensors that stand alone

[auris-bh1750](../examples/packages/bh1750) and [auris-veml7700](../examples/packages/veml7700) are drivers for light
sensors. Both are of version 2 of the driver interface and provide `sensor.light.v1`, so a board file can name either,
and the same program works with both: [examples/light.rs](../examples/light.rs) does. **No real sensor was ever
connected to them: they are only simulated.**

They are made for the [registry](../proposals/private-registry.md). They are not in the workspace of this repository,
and each has its own version, `Cargo.lock` and licence files, because `auris publish` packs only what is in the folder
of the package. A [light sensor](../apps/docs/content/docs/drivers/device-classes.md#a-light-sensor) shows them in a board file.
**They are not published yet.** Each takes `auris-device` from its folder in this repository, and names the
registry for when it is published. `auris-device` has to be published first. `scripts/registry_test.sh` publishes all
three into a registry of its own and builds a project with each sensor.

```bash
cd examples/packages/bh1750
cargo test                      # on this computer. Needs no compiler for the ESP32
```
