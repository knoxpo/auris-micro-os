---
description: The rules that every Auris driver keeps to, shown with the smallest one.
branch: main
code:
  - drivers/gpio-led/src/lib.rs
  - drivers/gpio-led/Cargo.toml
  - drivers/gpio-button/src/lib.rs
  - drivers/vl53l0x/src/lib.rs
---

# How a driver is made

Each driver is a small package of its own in [`drivers/`](../../../../../drivers). The one for a light is the smallest, so it shows the shape best:

```rust
#![no_std]
#![forbid(unsafe_code)]

use embedded_hal::digital::OutputPin;

pub struct Led<P> {
    output: P,
    active_low: bool,
    on: bool,
    accepted: bool,
}

impl<P: OutputPin> Led<P> {
    pub fn set(&mut self, on: bool) -> Result<(), P::Error> {
        self.accepted = false;
        self.output.set_state((on != self.active_low).into())?;
        self.on = on;
        self.accepted = true;
        Ok(())
    }
}
```

`P` is any pin that can be switched. The driver never learns which one.

## The rules

- **Only common traits.** Pins, buses and delays come in as traits of `embedded-hal` 1.0. 1-Wire has none there, so `auris-one-wire` brings one. A driver names no chip, no pin and no kernel.
- **No heap.** What a driver needs is in its own type. The one for the distance sensor uses 12 bytes for an answer.
- **No unsafe code.** The compiler refuses it.
- **An error is an error.** If the part does not answer, the caller gets a reason, and never a number that stands for "nothing".
- **It has the trait of its kind,** if there is one. A light has `Light` of the package `auris-device`, so a [program for any light](device-classes.md) can use it. The other drivers have no such trait yet.
- **It does not wait by itself.** The button driver is asked with the time, and the distance sensor is given a delay. In a program, that delay lets other threads run.

## A driver that a board file can name

A driver in a package of its own says in its `Cargo.toml` what it provides, what it is connected to and which options it has. The board module then makes it, so every such driver has the same `new`, with its bindings, a clock and its options. [Drivers for board files](../../../../../docs/packages.md#drivers-for-board-files) has all rules, and [`drivers/pwm-led`](../../../../../drivers/pwm-led) is a small example.

## Tests without the part

Because the pin is a trait, a test brings a pretend one. The test for the light keeps the level of the pin, and can make the pin fail on purpose. The one for the distance sensor pretends the whole sensor.

```bash
cargo test -p auris-gpio-led
```

For a [kind of device](device-classes.md) there are common tests in `auris-device`, with the feature `simulated`. The drivers for lights pass them.

Such a test shows that the driver does what its author expected of the part. Only the real part shows whether that was right.
