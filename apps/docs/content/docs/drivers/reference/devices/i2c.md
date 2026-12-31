---
description: A device on an I2C bus for a driver that the program brings, the bus itself and its errors.
branch: main
code:
  - tools/board/src/drivers.rs
  - crates/auris/src/wiring.rs
  - ports/esp32/kernel/src/i2c.rs
  - ports/esp32/chip/src/i2c.rs
---

# I2C

`auris-i2c-device` stands for any part that has no driver in Auris. [Use a driver](../../use-a-driver.md#a-crate-that-does-not-know-auris) shows it with a crate, step by step.

To install, connect and configure it, see the page of [any device on I2C](../../catalog/i2c-device.md).

::api crates/auris/src/wiring.rs I2cDevice
- I2cDevice.bus: Give `in_thread` of it to the driver.
- I2cDevice.address: As in the board file.

::api ports/esp32/kernel/src/i2c.rs I2cBus
- new: The board module calls it, so a program does not have to.
- new.bus: Which controller of the chip.
- new.clock: The pin of SCL.
- new.data: The pin of SDA.
- new.config: The speed.
- in_thread.cx: The context of this thread, which sleeps while others have the bus.
- in_thread.returns: The bus with the trait `I2c`.

::api ports/esp32/kernel/src/i2c.rs ThreadBus
- ThreadBus: It has the calls of the trait `I2c` of `embedded-hal`: `read`, `write`, `write_read` and `transaction`.

::api ports/esp32/chip/src/i2c.rs Error as I2cError
- Error: Why a transfer on a bus failed.
