---
description: Every type that the board module gives to a program, sorted by the driver behind it.
branch: main
code:
  - tools/board/src/drivers.rs
  - crates/auris/src/wiring.rs
---

# Devices in detail

A program cannot make a device itself. It gets each one from the [board module](../../../sdk/board-module.md), with its pins already set up. [Devices](../../../sdk/devices.md) shows them in use, and says that **no driver has been tried with a real part yet**.

| Driver in the board file | Type in the program | Its page |
|---|---|---|
| `auris-gpio-button` | `Button` | [Button](button.md) |
| `auris-gpio-led` | `Light` | [Light](light.md) |
| `auris-vl53l0x` | `DistanceSensor` | [Distance](distance.md) |
| `auris-adc-voltage` | `VoltageInput` | [Voltage](voltage.md) |
| `auris-ds18b20` | `TemperatureSensor` | [Temperature](temperature.md) |
| `auris-pwm` | `PwmOutput` | [PWM output](pwm.md) |
| `auris-pulse-input` | `PulseInput` | [Pulse input](pulse.md) |
| `auris-i2c-device` | `I2cDevice` | [I2C](i2c.md) |
| `auris-spi-device` | `SpiDevice` | [SPI](spi.md) |
| None, it is a [bus](../../../boards/board-files.md#buses) | `Uart` | [Serial line](uart.md) |
| None, it is a [bus](../../../boards/board-files.md#buses) | `OneWire` | [1-Wire](one-wire.md) |
| A [package](../../use-a-driver.md#a-driver-from-a-package) | The type of the package | [Kinds of devices](../device-classes/index.md) |

The [pins](pins.md) are what all of these are made of. A program gets none by its number.

## What every sensor returns

::api crates/auris/src/wiring.rs Reading
- Reading: The devices of Auris itself use this one. A driver from a package returns `device::Reading`, which also has a quality.
- Reading.value: Such as a `Distance`, a `Voltage` or a `Temperature`.
- Reading.at: When it was done.
