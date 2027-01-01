---
description: Test a driver or a program without the real part, and see how the drivers of Auris were tested.
branch: main
code:
  - crates/device/src/simulated.rs
  - crates/device/src/check.rs
  - testing/mock-indicator/src/lib.rs
  - examples/esp32/board-test/src/main.rs
---

# Testing

Everything here is only for tests. It is behind the feature `simulated` of `auris-device`, or in the folder `testing/` of the repository. A program that you flash does not have it, unless you ask for it.

| You want to | Use |
|---|---|
| Test a program for lights or sensors on your computer | [Pretended devices](simulated.md) |
| Test that a driver keeps the rules of its kind | [Checks for drivers](checks.md) |
| Run the tests of a driver | [`auris driver test`](../../cli/driver.md#auris-driver-test) |
| Run the tests of a project on the board | [`auris test`](../../cli/test.md) |
| Try a program before there is a pump or a valve | An LED with the driver [`auris-gpio-led`](../catalog/gpio-led.md). There is no driver for a real pump or valve |

Put the feature under `[dev-dependencies]`, and never under `[dependencies]`. Then only the tests have it:

```toml
[dev-dependencies]
auris-device = { path = "../auris-micro-os/crates/device", features = ["simulated"] }
```

## How the drivers were tested

**No driver was tried with a real part yet.** A pretended part answers as the datasheet says, so it has the same mistakes as our reading of it.

| Driver | On the computer, with a pretended part | On the ESP32 |
|---|---|---|
| [Button](../catalog/gpio-button.md) | Passes | `board-test` passes with nothing connected |
| [Light](../catalog/gpio-led.md) | Passes | `board-test` passes with nothing connected |
| [Light with a brightness](../catalog/pwm-led.md) | Passes the checks for lights | Not run |
| [RGB light](../catalog/rgb-led.md) | Passes the checks for lights | Not run |
| [LED strip WS2812](../catalog/ws2812.md) | Passes the checks for strips | With nothing connected, all bits for 300 LEDs were [read back from the pin](../../../../../../benchmarks/led-strip-esp32.txt) and were right, also beside the radio and while flash was erased |
| [VL53L0X](../catalog/vl53l0x.md) | Passes the checks for distance sensors | `board-test` passes with nothing connected |
| [Voltage](../catalog/adc-voltage.md) | Passes | `board-test` passes with nothing connected |
| [DS18B20](../catalog/ds18b20.md) | Passes the checks for temperature sensors | Read pretended sensors |
| [BH1750](../catalog/bh1750.md), [VEML7700](../catalog/veml7700.md) | Passes the checks for light sensors | Started in an emulator, without a sensor |
| [SHT3x](../catalog/sht3x.md) | Passes the checks for its three kinds | Passes in the emulator, with a pretended sensor |
| [PWM](../catalog/pwm.md), [pulse input](../catalog/pulse-input.md) | | Pass their own tests with nothing connected |
| [Any other device on I2C](../catalog/i2c-device.md) | | The bus passes its tests with nothing connected |
| [Any other device on SPI](../catalog/spi-device.md) | | Passes. The chip hears what it sends |
