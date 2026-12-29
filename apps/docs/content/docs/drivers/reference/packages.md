---
description: The seven driver packages themselves, for use without the board module or without Auris.
branch: main
code:
  - drivers/gpio-button/src/lib.rs
  - drivers/gpio-led/src/lib.rs
  - drivers/mock-indicator/src/lib.rs
  - drivers/pwm-led/src/lib.rs
  - drivers/vl53l0x/src/lib.rs
  - drivers/adc-voltage/src/lib.rs
  - drivers/ds18b20/src/lib.rs
  - crates/one-wire/src/lib.rs
---

# Driver packages

Each driver is a package of its own that knows no chip and no kernel. A program on Auris uses the [devices](devices.md) instead, which connect these to both. [How a driver is made](../inside.md) has their rules.

The lights also have the traits of their [kind of device](device-classes.md).

`P` is any pin, `B` any I2C bus and `E` its error, from the traits of `embedded-hal` 1.0. For the DS18B20, `B` is any 1-Wire bus, from the trait `Bus` of `auris-one-wire`.

**Package `auris-gpio-button`**

::api-inside drivers/gpio-button/src/lib.rs Button
- Button: A button on a pin. It does not wait: call `poll` every few milliseconds with the time.

**Package `auris-gpio-led`**

::api-inside drivers/gpio-led/src/lib.rs Led
- Led: A light on a pin, on or off.
- set: Switches it on with `true`, and off with `false`.

**Package `auris-mock-indicator`**

::api-inside drivers/mock-indicator/src/lib.rs Indicator
- Indicator: A light that stands for a pump or a valve on a test bench. It goes off when the program drops it.
- set: Switches it on with `true`, and off with `false`.

**Package `auris-pwm-led`**. The board file cannot name it yet. [The program makes it](../device-classes.md#a-light-with-a-brightness).

::api-inside drivers/pwm-led/src/lib.rs PwmLed

::api-inside drivers/pwm-led/src/lib.rs Bind as pwm_led::Bind

::api-inside drivers/pwm-led/src/lib.rs Options as pwm_led::Options

**Package `auris-vl53l0x`**

::api-inside drivers/vl53l0x/src/lib.rs Vl53l0x
- Vl53l0x: The distance sensor on an I2C bus.

::api-inside drivers/vl53l0x/src/lib.rs Error
- Error: Why there is no distance.

::api-inside drivers/vl53l0x/src/lib.rs ADDRESS

**Package `auris-adc-voltage`**

::api-inside drivers/adc-voltage/src/lib.rs Scale

::api-inside drivers/adc-voltage/src/lib.rs Point

::api-inside drivers/adc-voltage/src/lib.rs READINGS

**Package `auris-ds18b20`**

::api-inside drivers/ds18b20/src/lib.rs Ds18b20

::api-inside drivers/ds18b20/src/lib.rs FAMILY

**Package `auris-one-wire`**, which is no driver itself. It has the trait, the errors, the addresses and the search, which are [in `auris::wiring` too](devices.md).

::api-inside crates/one-wire/src/lib.rs checksum

::api-inside crates/one-wire/src/lib.rs MATCH

::api-inside crates/one-wire/src/lib.rs SKIP
