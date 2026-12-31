# Devices in detail

A program cannot make a device itself. It gets each one from the [board module](/docs/sdk/board-module.md), with its pins already set up. [Devices](/docs/sdk/devices.md) shows them in use, and says that **no driver has been tried with a real part yet**.

| Driver in the board file | Type in the program | Its page |
|---|---|---|
| `auris-gpio-button` | `Button` | [Button](/docs/drivers/reference/devices/button.md) |
| `auris-gpio-led` | `Light` | [Light](/docs/drivers/reference/devices/light.md) |
| `auris-vl53l0x` | `DistanceSensor` | [Distance](/docs/drivers/reference/devices/distance.md) |
| `auris-adc-voltage` | `VoltageInput` | [Voltage](/docs/drivers/reference/devices/voltage.md) |
| `auris-ds18b20` | `TemperatureSensor` | [Temperature](/docs/drivers/reference/devices/temperature.md) |
| `auris-pwm` | `PwmOutput` | [PWM output](/docs/drivers/reference/devices/pwm.md) |
| `auris-pulse-input` | `PulseInput` | [Pulse input](/docs/drivers/reference/devices/pulse.md) |
| `auris-i2c-device` | `I2cDevice` | [I2C](/docs/drivers/reference/devices/i2c.md) |
| `auris-spi-device` | `SpiDevice` | [SPI](/docs/drivers/reference/devices/spi.md) |
| None, it is a [bus](/docs/boards/board-files.md#buses) | `Uart` | [Serial line](/docs/drivers/reference/devices/uart.md) |
| None, it is a [bus](/docs/boards/board-files.md#buses) | `OneWire` | [1-Wire](/docs/drivers/reference/devices/one-wire.md) |
| A [package](/docs/drivers/use-a-driver.md#a-driver-from-a-package) | The type of the package | [Kinds of devices](/docs/drivers/reference/device-classes.md) |

The [pins](/docs/drivers/reference/devices/pins.md) are what all of these are made of. A program gets none by its number.

## What every sensor returns

## `Reading`

```rust
pub struct Reading<T> {
    pub value: T,
    pub at: Instant,
}
```

What a sensor measured, and when it was done. How old it may be is for the program to say.

The devices of Auris itself use this one. A driver from a package returns `device::Reading`, which also has a quality.

**Fields**

| Name | Type | What it is |
|---|---|---|
| `value` | `T` | Such as a `Distance`, a `Voltage` or a `Temperature`. |
| `at` | `Instant` | When it was done. |

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/wiring.rs#L27)
