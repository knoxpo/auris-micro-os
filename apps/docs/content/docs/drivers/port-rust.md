---
description: Take a Rust driver from crates.io, use it as it is, or put it behind a kind of device so that a board file can name it.
branch: main
code:
  - examples/packages/ported/Cargo.toml
  - examples/packages/ported/src/lib.rs
  - examples/packages/ported/src/lumen.rs
  - examples/esp32/page-examples/src/driver_guides.rs
  - crates/device/src/lib.rs
  - crates/auris/src/wiring/outside.rs
  - tools/cli/src/driver.rs
---

# Port a Rust driver

A driver for `embedded-hal` 1.0 mostly needs no port. Decide first how far you want to go:

| You want | Do |
|---|---|
| The part in one program | [Use the crate as it is](#use-it-as-it-is) |
| A board file that names it, or a program that works with other parts too | [Put it in a package for Auris](#put-it-in-a-package-for-auris) |

## Does the crate fit?

Look at its `Cargo.toml` and its first page:

| Look for | Fits |
|---|---|
| `embedded-hal = "1"` | Yes |
| `embedded-hal-async = "1"` | Yes, and the wrapper gets smaller |
| `embedded-hal = "0.2"` | No. Look for a newer version, or change it: most often the names of the traits and `delay_ms` |
| `#![no_std]` | It has to be there. A crate that needs `std` does not build for the chip |
| `alloc` or `extern crate alloc` | Only if your program has a heap. Auris drivers use none |
| `esp-idf-sys`, `esp-hal` or another crate for one chip | No. It wants the hardware for itself |
| Its licence | It has to allow what you plan |

## Use it as it is

The example stands for any crate from crates.io. Its part does not exist. It has a `new` with the bus and the address, as most do:

```toml
[devices.window]
driver = "auris-i2c-device"
bind = { bus = "i2c0" }
address = 0x46
```

```rust
use acme_lumen::lumen::LumenSensor;

let mut sensor = LumenSensor::new(board.window.bus.in_thread(&cx), board.window.address);
```

[Use a driver](use-a-driver.md#a-crate-that-does-not-know-auris) says what to give for each trait. You are done if one program is all that you need.

## Put it in a package for Auris

The package is a thin layer. The crate still talks to the part, and the layer makes three things fit:

| The crate has | Auris wants |
|---|---|
| A bus that blocks | A bus that is async |
| A `new` of its own | `new(Bind, clock, Options)` |
| Its own methods and errors | The trait and the errors of [a kind of device](device-classes.md) |

This works for the kinds and connections in [Does it fit?](create.md#1-does-it-fit) The whole example is [`examples/packages/ported`](../../../../../examples/packages/ported).

**1. Start the package.**

```bash
auris driver new acme-lumen --kind light-sensor
```

Add the crate and `embedded-hal` to `[dependencies]`, and take out the registers and the option of the template. [Create a driver](create.md#2-start-with-a-template) explains the files.

**2. Turn the bus around.** For a crate that blocks, this is always the same code:

```rust
/// The bus of Auris, which is async, for a driver that blocks.
#[derive(Debug)]
struct Blocking<B>(B);

impl<B: ErrorType> ErrorType for Blocking<B> {
    type Error = B::Error;
}

impl<B: I2c> embedded_hal::i2c::I2c for Blocking<B> {
    fn transaction(
        &mut self,
        address: u8,
        operations: &mut [Operation<'_>],
    ) -> Result<(), B::Error> {
        wait(self.0.transaction(address, operations))
    }
}
```

A crate for `embedded-hal-async` takes `bind.bus` directly, and you can leave this out.

**3. Keep the crate's driver inside yours:**

```rust
#[derive(Debug)]
pub struct Lumen<B, T> {
    sensor: LumenSensor<Blocking<B>>,
    clock: T,
}

impl<B: I2c, T: DelayNs + Clock> Lumen<B, T> {
    pub fn new(bind: Bind<B>, clock: T, options: Options) -> Self {
        Self {
            sensor: LumenSensor::new(Blocking(bind.bus), options.address),
            clock,
        }
    }
}
```

If its `new` already talks to the part, make it at the first measurement and not here. `new` of an Auris driver cannot fail.

**4. Translate the errors.** Say what happened, and do not make everything `Bus`:

```rust
fn error<E: embedded_hal::i2c::Error>(error: lumen::Error<E>) -> Error {
    match error {
        lumen::Error::I2c(error) => Error::i2c(error),
        lumen::Error::Saturated => Error::Unsupported,
    }
}
```

**5. Fill in the trait.** Look at the units: this crate gives whole lux, and Auris wants thousandths.

```rust
    async fn measure_light(&mut self) -> Result<Reading<Illuminance>, Error> {
        self.sensor.start().map_err(error)?;
        self.clock
            .delay_ms(LumenSensor::<Blocking<B>>::MEASURE_MS)
            .await;
        let (light, quality) = match self.sensor.read_lux() {
            Ok(0) => (FINEST, Quality::AtMost),
            Ok(lux) => {
                let millilux = u32::from(lux) * 1000;
                (Illuminance { millilux }, Quality::Good)
            }
            Err(lumen::Error::Saturated) => (MOST, Quality::AtLeast),
            Err(other) => return Err(error(other)),
        };
        Ok(Reading::new(light, self.clock.now(), quality))
    }
```

**Wait with the clock of Auris between two calls of the crate.** Then the other threads and tasks go on.

**6. Test and use it** as in [Create a driver](create.md#6-test-it-without-the-part). `check::light_sensor` finds most mistakes of a port: a wrong unit, an old value, darkness as 0.

## If the crate waits by itself

Some crates take a delay and wait inside one long call. Give it one that is made like `Blocking`: its `delay_ns` calls `wait(self.0.delay_ns(ns))`. In a thread that works, and the thread sleeps meanwhile. In an [async task](../kernel/async-tasks.md), `wait` panics as soon as such a delay has to wait. So:

- use calls of the crate that only start and only read, if it has them
- or write in the README that the driver is for `in_thread` only

## Before you give it to others

- Name the crate, its version and its licence in your README.
- Fix the version, such as `lumen = "=1.4.2"`, if you rely on how it behaves inside.
- Say what was tried with the real part.
