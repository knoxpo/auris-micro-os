---
description: Every driver that there is, with a page on how to install, connect, configure and use it.
branch: main
code: [tools/board/src/drivers.rs, drivers/pwm-led/src/lib.rs, examples/packages/bh1750/src/lib.rs]
---

# All drivers

Each driver has a page with the same steps: install it, connect the part, configure it, and run a whole program.

| For | Package | Connected by | Install |
|---|---|---|---|
| [Button](gpio-button.md) | `auris-gpio-button` | A pin | Nothing to do |
| [Light](gpio-led.md) | `auris-gpio-led` | A pin | Nothing to do |
| [Light with a brightness](pwm-led.md) | `auris-pwm-led` | PWM | `auris add` |
| [RGB light](rgb-led.md) | `auris-rgb-led` | Three PWM outputs | `auris add` |
| [LED strip WS2812](ws2812.md) | `auris-ws2812` | A pin, with an output that only one strip can have | `auris add` |
| [Distance sensor VL53L0X](vl53l0x.md) | `auris-vl53l0x` | I2C | Nothing to do |
| [Voltage](adc-voltage.md) | `auris-adc-voltage` | The ADC | Nothing to do |
| [Temperature sensor DS18B20](ds18b20.md) | `auris-ds18b20` | 1-Wire | Nothing to do |
| [Light sensor BH1750](bh1750.md) | `auris-bh1750` | I2C | `auris add` |
| [Light sensor VEML7700](veml7700.md) | `auris-veml7700` | I2C | `auris add` |
| [Temperature and humidity sensor SHT3x](sht3x.md) | `auris-sht3x` | I2C | `auris add` |
| [PWM output](pwm.md) | `auris-pwm` | A pin | Nothing to do |
| [Pulse input](pulse-input.md) | `auris-pulse-input` | A pin | Nothing to do |
| [Any other device on I2C](i2c-device.md) | `auris-i2c-device` | I2C | Nothing to do |
| [Any other device on SPI](spi-device.md) | `auris-spi-device` | SPI | Nothing to do |

- **Nothing to do** means that the driver comes with Auris. An entry in the board file switches it on, and a program carries only the drivers that it names.
- **`auris add`** means that the project adds a package first. None of these is in a marketplace yet, so the command takes it from the repository on GitHub. Each page has the whole line.

A device on a serial line needs no driver here: see [serial lines](../serial-lines.md). For a part that is not in this list, see [Use a driver](../use-a-driver.md), or [create one](../create.md).

**No driver was tried with a real part yet.** [Testing](../testing/index.md) says what was tested.
