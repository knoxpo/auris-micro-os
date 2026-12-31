---
description: A device on an SPI bus for a driver that the program brings, the bus itself and its error.
branch: main
code:
  - tools/board/src/drivers.rs
  - ports/esp32/kernel/src/spi.rs
  - ports/esp32/chip/src/spi.rs
---

# SPI

`auris-spi-device` stands for any part on SPI. [A device on SPI](../../../sdk/devices.md#a-device-on-spi) shows it in use. Its test passes on the ESP32 with nothing connected. **No real part was tried yet.**

To install, connect and configure it, see the page of [any device on SPI](../../catalog/spi-device.md).

::api ports/esp32/kernel/src/spi.rs SpiDevice
- in_thread.cx: The context of this thread, which sleeps while others have the bus.
- in_thread.returns: The device with the trait `SpiDevice`.

::api ports/esp32/kernel/src/spi.rs ThreadSpi
- ThreadSpi: It has the calls of the trait `SpiDevice` of `embedded-hal`: `read`, `write`, `transfer`, `transfer_in_place` and `transaction`. The chip select is low from the start of a transaction to its end. The thread sleeps while others have the bus, and while a piece of up to 64 bytes takes longer than 20 us.

::api ports/esp32/chip/src/spi.rs Error as SpiError

::api ports/esp32/kernel/src/spi.rs SpiBus
- new: The board module calls it, so a program does not have to.
- new.bus: Which controller of the chip.
- new.clock: The pin of SCK.
- new.mosi: The pin to the devices, if there is one.
- new.miso: The pin from the devices, if there is one.
