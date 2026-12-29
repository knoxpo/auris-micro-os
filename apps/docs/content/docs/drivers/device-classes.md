---
description: One interface for each kind of device, such as a light, so that a program stays the same with another part.
branch: main
code:
  - crates/device/src/lib.rs
  - crates/device/src/light/v1.rs
  - crates/device/src/light_sensor/v1.rs
  - crates/device/src/simulated.rs
  - crates/device/src/check.rs
  - crates/auris/src/wiring.rs
  - crates/auris/tests/devices.rs
  - drivers/pwm-led/src/lib.rs
  - proposals/device-classes.md
---

# Kinds of devices

A program that blinks a light does not have to know which light it is. It can ask for the **kind** of device, such as "a light". Then the same program works with a light on a pin and with one on a PWM output.

This part is new, and its first version can still change. **It was only simulated:** it passes tests on the computer, and no real light and no real light sensor was used.

## One program for every light

```rust
use auris::device::{Error, light::v1::Light, wait};

fn signal(cx: &ThreadCx, mut lamp: impl Light) -> Result<(), Error> {
    for _ in 0..3 {
        wait(lamp.turn(true))?;
        cx.sleep(Duration::from_millis(200));
        wait(lamp.turn(false))?;
        cx.sleep(Duration::from_millis(200));
    }
    Ok(())
}
```

`impl Light` means: anything that can do what a light can do. The light of the [board module](../sdk/board-module.md) fits, with `in_thread`:

```rust
signal(&cx, board.light.in_thread(&cx))?;
```

The program behind `in_thread` sees only a light, and not which part it is. `board.light.set(true)` still works too.

## What there is

| Name | Trait | What it can do | Drivers |
|---|---|---|---|
| `light.v1` | `light::v1::Light` | On and off | `auris-gpio-led`, `auris-mock-indicator`, `auris-pwm-led` |
| `light.dim.v1` | `light::v1::Dim` | A brightness | `auris-pwm-led` |
| `light.color.v1` | `light::v1::Color` | A colour | None yet |
| `light.strip.v1`, `light.bank.v1` | `light::v1::Lights` | Many lights in a row, with or without colours | None yet |
| `sensor.light.v1` | `light_sensor::v1::LightSensor` | One measurement of the light | None yet |
| `sensor.light.continuous.v1` | `light_sensor::v1::ContinuousLight` | One measurement after the other | None yet |

A program lists everything that it needs, such as `impl Light + Dim`. If the part cannot do it, the program does not compile, and the message says what is missing:

```text
error[E0277]: `Lamp` cannot be dimmed
   = note: choose a driver that provides `light.dim.v1`
```

[Kinds of devices in detail](reference/device-classes.md) has every method.

## A light with a brightness

The driver `auris-pwm-led` makes a light of a [PWM output](../sdk/devices.md#pwm). **The board file cannot name this driver yet.** So the board file has an `auris-pwm`, here `lamp`, the project adds the package `auris-pwm-led`, and the program puts the two together:

```rust
use auris::device::light::v1::{Brightness, Dim};
use auris_pwm_led::{Bind, Options, PwmLed};

let mut lamp = PwmLed::new(Bind { output: board.lamp }, (), Options {});
wait(lamp.set_brightness(Brightness::percent(20)))?;
signal(&cx, &mut lamp)?;
```

- `set_brightness` does not turn the light on. The light is full at the start.
- The brightness is the light that comes out. To the eye, half of it looks much brighter than half.
- Above 0 a light never becomes dark, however small the brightness is.

## When something fails

```rust
match wait(board.light.in_thread(&cx).turn(true)) {
    Ok(()) => println!("on"),
    Err(error) => println!("nobody knows what the light shows: {error:?}"),
}
```

- All drivers use the same short list of errors, so the program does not depend on the part.
- After an error, `is_on()` of the trait is `None`. The next call that works brings everything that the program wanted before.
- `is_on()` is also `None` before the first `turn`, because a light with a chip of its own can still be on from before a restart.
- Nothing measures the light. `Some(true)` means that the pin or the part took the order.

## In an async task

The methods are async. In a thread, `wait` calls them. The device puts the thread to sleep meanwhile. In an [async task](../kernel/async-tasks.md), write `lamp.turn(true).await`. A pin and a PWM output have nothing to wait for. The I2C bus of the board module is not async yet, so there the other tasks of the thread wait too.

## Tests on the computer

With the feature `simulated` of `auris`, `auris::device::simulated` has pretended devices. Use it only for tests on the computer. `SimulatedLight` keeps what it was told, and fails if the test wants that. `SimulatedLightSensor` gives the answers that the test prepared.

`auris::device::check` has the tests that every driver of a kind has to pass. A driver of your own can use them too.

## What it costs

ESP32, a release for the smallest size, with one light that goes on and off. No program reserves more RAM.

| | Micro | Nano |
|---|---|---|
| `Light` through its trait, instead of `set` | 0 bytes of flash | 0 bytes |
| The same with `in_thread` | 16 bytes | 16 bytes |
| `auris-pwm-led`, on and off, instead of `set_duty_cycle` | 72 bytes | 72 bytes |
| `auris-pwm-led` with a brightness, instead of `set_duty_cycle` | 92 bytes | 80 bytes |

The [proposal](../../../../../proposals/device-classes.md) says what comes next: drivers for light sensors and strips, and a board file that names the kind of device.
