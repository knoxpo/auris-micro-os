---
description: What a driver is in Auris, and those that come with it.
branch: main
code:
  - drivers/gpio-button/src/lib.rs
  - drivers/gpio-led/src/lib.rs
  - drivers/pwm-led/src/lib.rs
  - drivers/vl53l0x/src/lib.rs
  - drivers/adc-voltage/src/lib.rs
  - drivers/ds18b20/src/lib.rs
  - crates/auris/src/wiring.rs
  - tools/board/src/check.rs
---

# Drivers

| You want to | Read |
|---|---|
| Install and configure a driver that exists | [All drivers](catalog/index.md) |
| Know which way fits your part | [Use a driver](use-a-driver.md) |
| Write a driver for a part that has none | [Create a driver](create.md), with `auris driver new` |
| Bring a crate or C code that exists | [Port a Rust driver](port-rust.md), [Port a C driver](port-c.md) |
| Test without the real part | [Testing](testing/index.md) |
| Look up a call, a setting or an error | [Reference](reference/index.md) |

A driver knows one kind of part: a button, a light, a sensor. It does not know which pin the part is on, which chip runs it, or that there is a kernel.

Three things meet in a program, and each knows only its own side:

| | Knows |
|---|---|
| The [board file](../boards/board-files.md) | Which part is on which pin or bus, and which driver it needs |
| The driver | How to talk to the part |
| Your program | The name of the device |

The [board module](../sdk/board-module.md) puts them together. So the wiring can change without a change in the program, and a driver can serve any chip that has the common traits of `embedded-hal` 1.0.

## The drivers that come with Auris

| Package | For | Reaches the part through |
|---|---|---|
| [`auris-gpio-button`](catalog/gpio-button.md) | A button | A pin |
| [`auris-gpio-led`](catalog/gpio-led.md) | A light, on or off | A pin |
| [`auris-pwm-led`](catalog/pwm-led.md) | A [light with a brightness](device-classes.md#a-light-with-a-brightness). The project has to add this package | A PWM output |
| [`auris-rgb-led`](catalog/rgb-led.md) | A [light with a colour](device-classes.md#a-light-with-a-colour). The project has to add this package | Three PWM outputs |
| [`auris-ws2812`](catalog/ws2812.md) | A [strip of LEDs](device-classes.md#a-strip-of-leds). The project has to add this package | A pin, for one strip |
| [`auris-vl53l0x`](catalog/vl53l0x.md) | The distance sensor VL53L0X | I2C |
| [`auris-adc-voltage`](catalog/adc-voltage.md) | A voltage, also behind two resistors | Readings of the ADC |
| [`auris-ds18b20`](catalog/ds18b20.md) | The temperature sensor DS18B20 | 1-Wire |

Two drivers for [light sensors](device-classes.md#a-light-sensor), [`auris-bh1750`](catalog/bh1750.md) and [`auris-veml7700`](catalog/veml7700.md), are beside them in `examples/packages`. They are made for a registry, and are not published yet. A project has to add one.

**No driver has been tried with a real part yet.** [Testing](testing/index.md) says what was tested.

[PWM](../sdk/devices.md#pwm) and [pulse inputs](../sdk/devices.md#pulses) are pins with a setting, so they are part of the system and no packages.

[Devices](../sdk/devices.md) shows how to use each of them. With [kinds of devices](device-classes.md), a program for a light works with every light.

## A part without a driver here

A board file can also name a [driver from a package](device-classes.md#a-driver-from-a-package) that the project has. For a part without such a driver, two drivers stand for any part on a bus:

- `auris-i2c-device` gives your program the I2C bus and the address. A driver that takes the `I2c` trait of `embedded-hal` 1.0 can use it. See [any other device on a bus](../sdk/devices.md#any-other-device-on-a-bus).
- `auris-spi-device` does the same for a part on SPI, with the `SpiDevice` trait. See [a device on SPI](../sdk/devices.md#a-device-on-spi). No real part was tried yet.

A program can also use [a 1-Wire bus](../sdk/devices.md#a-temperature) itself. A part with a serial line needs no driver in the board file: the board module has [the line itself](serial-lines.md).

There is no such way for other pins yet: `auris` gives a program [no pins by their number](../sdk/board-module.md#no-pins-by-number).

[Create a driver](create.md) makes one of your own, step by step. A package can also bring a [driver in C](c-drivers.md). What a package says about itself in its `Cargo.toml` is in [Packages](../../../../../docs/packages.md).
