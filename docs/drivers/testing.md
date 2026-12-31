# Testing

Everything here is only for tests. It is behind the feature `simulated` of `auris-device`, or in the folder `testing/` of the repository. A program that you flash does not have it, unless you ask for it.

| You want to | Use |
|---|---|
| Test a program for lights or light sensors on your computer | [Pretended devices](/docs/drivers/testing/simulated.md) |
| Test that a driver keeps the rules of its kind | [Checks for drivers](/docs/drivers/testing/checks.md) |
| Run the tests of a driver | [`auris driver test`](/docs/cli/driver.md#auris-driver-test) |
| Run the tests of a project on the board | [`auris test`](/docs/cli/test.md) |
| Try a program before there is a pump or a valve | An LED with the driver [`auris-gpio-led`](/docs/drivers/catalog/gpio-led.md). There is no driver for a real pump or valve |

Put the feature under `[dev-dependencies]`, and never under `[dependencies]`. Then only the tests have it:

```toml
[dev-dependencies]
auris-device = { path = "../auris-micro-os/crates/device", features = ["simulated"] }
```

## How the drivers were tested

**No driver was tried with a real part yet.** A pretended part answers as the datasheet says, so it has the same mistakes as our reading of it.

| Driver | On the computer, with a pretended part | On the ESP32 |
|---|---|---|
| [Button](/docs/drivers/catalog/gpio-button.md) | Passes | `board-test` passes with nothing connected |
| [Light](/docs/drivers/catalog/gpio-led.md) | Passes | `board-test` passes with nothing connected |
| [Light with a brightness](/docs/drivers/catalog/pwm-led.md) | Passes the checks for lights | Not run |
| [VL53L0X](/docs/drivers/catalog/vl53l0x.md) | Passes | `board-test` passes with nothing connected |
| [Voltage](/docs/drivers/catalog/adc-voltage.md) | Passes | `board-test` passes with nothing connected |
| [DS18B20](/docs/drivers/catalog/ds18b20.md) | Passes | Read pretended sensors |
| [BH1750](/docs/drivers/catalog/bh1750.md), [VEML7700](/docs/drivers/catalog/veml7700.md) | Passes the checks for light sensors | Started in an emulator, without a sensor |
| [SHT3x](/docs/drivers/catalog/sht3x.md) | Passes | Passes in the emulator, with a pretended sensor |
| [PWM](/docs/drivers/catalog/pwm.md), [pulse input](/docs/drivers/catalog/pulse-input.md) | | Pass their own tests with nothing connected |
| [Any other device on I2C](/docs/drivers/catalog/i2c-device.md) | | The bus passes its tests with nothing connected |
| [Any other device on SPI](/docs/drivers/catalog/spi-device.md) | | Passes. The chip hears what it sends |
