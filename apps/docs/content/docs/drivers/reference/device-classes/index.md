---
description: What every kind of device shares, which is the call, the value, the time and the errors.
branch: main
code:
  - crates/device/src/lib.rs
---

# Kinds of devices in detail

All of this is in `auris::device`, and in the package `auris-device` for a driver. [Kinds of devices](../../device-classes.md) shows it in use, and says that it **was only simulated**. Version 1 of each kind can still change until real parts were tried.

| Page | Has |
|---|---|
| [Lights](light.md) | `light.v1`, `light.dim.v1`, `light.color.v1`, `light.strip.v1` and `light.bank.v1` |
| [Light sensors](light-sensor.md) | `sensor.light.v1` and `sensor.light.continuous.v1` |
| [Temperature and humidity](climate.md) | `sensor.temperature.v1`, `sensor.humidity.v1` and `sensor.climate.v1` |
| [Distance sensors](distance.md) | `sensor.distance.v1` |
| [For drivers](for-drivers.md) | The clock, and what the board module gives to a driver |

Pretended devices and the checks for drivers are in [Testing](../../testing/index.md).

The rest of this page is the same for every kind.

::api crates/device/src/lib.rs wait as device::wait
- wait.call: The call of a device, without `.await`.
- wait.returns: What the call returns.

```rust
match wait(lamp.turn(true)) {
    Ok(()) => println!("on"),
    Err(error) => println!("{error:?}"),
}
```

::api crates/device/src/lib.rs Error as device::Error
- i2c.error: Any error of an I2C bus with the traits of `embedded-hal`.
- i2c.returns: `NoAnswer` if nobody has the address, otherwise mostly `Bus`.

::api crates/device/src/lib.rs Reason as device::Reason
- Reason.TooClose: Something is nearer than the part can measure.
- Reason.TooFar: It is farther away than the part can measure.

::api crates/device/src/lib.rs Reading as device::Reading
- Reading.quality: Whether it is the value itself or only a limit.
- new.value: What was measured, with its unit in the type.
- new.at: The time from the clock of the driver.
- new.quality: `Good`, or what is wrong with it.

::api crates/device/src/lib.rs Quality as device::Quality
- Quality.Good: The value is what the part measured.

::api crates/device/src/lib.rs Time as device::Time
