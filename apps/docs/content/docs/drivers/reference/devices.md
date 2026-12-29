---
description: Button, Light, DistanceSensor, PwmOutput, PulseInput and the others, with each call, result and error.
branch: main
code:
  - crates/auris/src/wiring.rs
  - crates/auris/src/wiring/uart.rs
  - crates/auris/src/wiring/pwm.rs
  - crates/auris/src/wiring/pulse.rs
  - crates/auris/src/wiring/one_wire.rs
  - crates/one-wire/src/lib.rs
  - drivers/ds18b20/src/lib.rs
  - ports/esp32/chip/src/pulse.rs
  - drivers/gpio-button/src/lib.rs
  - drivers/vl53l0x/src/lib.rs
  - drivers/adc-voltage/src/lib.rs
  - ports/esp32/kernel/src/adc.rs
  - ports/esp32/kernel/src/i2c.rs
  - ports/esp32/kernel/src/uart.rs
  - ports/esp32/chip/src/i2c.rs
  - ports/esp32/chip/src/uart.rs
  - ports/esp32/kernel/src/spi.rs
  - ports/esp32/chip/src/spi.rs
  - ports/esp32/chip/src/pin.rs
---

# Devices in detail

A program cannot make a device itself. It gets each one from the [board module](../../sdk/board-module.md), with its pins already set up. [Devices](../../sdk/devices.md) shows them in use, and says that **no driver has been tried with a real part yet**.

::api crates/auris/src/wiring.rs Button

::demo button-events Hold a button for longer or shorter, to see which events a thread gets. The settings are those of a board file that names none: 50 ms to be steady, and 1000 ms for a long press.

```rust
fn watch(cx: &ThreadCx, bell: &mut Button) {
    match bell.next(cx, Deadline::NEVER) {
        Ok(ButtonEvent::Pressed) => println!("pressed"),
        Ok(ButtonEvent::LongPressed) => println!("still pressed"),
        Ok(ButtonEvent::Released) => println!("let go"),
        Err(TimedOut) => println!("nothing happened"),
    }
}
```

::api drivers/gpio-button/src/lib.rs Event as ButtonEvent
- Event: What a button reports. `Pressed` comes first, and `Released` last.

::api crates/auris/src/wiring.rs Light
- Light= A light, on or off. It is off at first, and after a panic. While the chip resets, only a resistor on the board can keep it off.
- set: Switches it on with `true`, and off with `false`.
- is_on: What was set last. Nothing measures the light itself.

::api crates/auris/src/wiring.rs Indicator
- Indicator= A light that stands for a pump or a valve on a test bench. It is only for a light: nothing here makes it safe to connect a real one. It works like `Light`, and it is also off once the program drops it.
- set: Switches it on with `true`, and off with `false`.
- is_on: What was set last.

::api crates/auris/src/wiring.rs DistanceSensor

```rust
fn look(cx: &ThreadCx, sensor: &mut DistanceSensor) {
    match sensor.measure(cx) {
        Ok(reading) => println!("{} mm", reading.value.millimeters),
        Err(error) => println!("no distance: {error:?}"),
    }
}
```

::api drivers/vl53l0x/src/lib.rs Distance
- Distance: What the sensor measured.

::api crates/auris/src/wiring.rs DistanceError
- DistanceError: [Devices](../../sdk/devices.md#a-distance) lists all of them. If the sensor measured and got no distance, the error has a `NoDistance` with the reason.

::api drivers/vl53l0x/src/lib.rs Reason as NoDistance
- Reason: Why the sensor measured and got no distance.

::api crates/auris/src/wiring.rs VoltageInput

```rust
fn check(cx: &ThreadCx, battery: &mut VoltageInput) {
    match battery.measure(cx) {
        Ok(reading) => println!("{} mV", reading.value.millivolts),
        Err(error) => println!("no voltage: {error:?}"),
    }
}
```

::api drivers/adc-voltage/src/lib.rs Voltage
- Voltage: A voltage, and not how full a battery is.

::api ports/esp32/kernel/src/adc.rs AnalogError

::api crates/auris/src/wiring.rs Reading
- Reading: `value` is a `Distance` or a `Voltage`.

::api crates/auris/src/wiring.rs I2cDevice

::api crates/auris/src/wiring/pwm.rs PwmOutput

::api crates/auris/src/wiring/pulse.rs PulseInput

::api ports/esp32/chip/src/pulse.rs Pulse

::api ports/esp32/chip/src/pulse.rs Wave

::api ports/esp32/chip/src/pulse.rs Error as PulseError

::api crates/auris/src/wiring/one_wire.rs TemperatureSensor

::api drivers/ds18b20/src/lib.rs Temperature

::api drivers/ds18b20/src/lib.rs Error as TemperatureError
**Serial lines.** The board module has one of these for each UART that the board file names. [Serial lines](../serial-lines.md) shows them in use, and says what was tested. **No real device was tried yet.**

::api crates/auris/src/wiring/uart.rs Uart
- Uart: UART1 or UART2, with its pins, its speed and its frame from the board file.
- read: Also says where input is missing: first come the bytes before that place, then `UartError::Lost` once, then those behind it.
- write: At the deadline, the first part of the bytes may already be on its way.
- flush: Use it before you switch off the device, for example.
- in_thread: For code that takes the traits `Read` and `Write` of `embedded-io`.

::api ports/esp32/kernel/src/uart.rs ThreadUart
- ThreadUart: It has the calls of `embedded-io`, such as `read_exact` and `write_all`. Each single `read`, `write` and `flush` ends after the limit that `in_thread` got. `read_exact` and `write_all` make several of them, and can take that long for each. If `read_exact` fails, the bytes that it had already are gone.

::api ports/esp32/kernel/src/uart.rs UartError

::api ports/esp32/chip/src/uart/buffer.rs Lost as LostInput
- Lost: What `UartError::Lost` holds.

::api ports/esp32/chip/src/uart.rs Parity
- Parity: The board file sets it. Both ends of the line need the same.

**Buses.** Several devices can share one bus. These are what a driver of your own talks to.

::api ports/esp32/kernel/src/i2c.rs I2cBus
- new: The board module calls it, so a program does not have to.

::api ports/esp32/kernel/src/i2c.rs ThreadBus
- ThreadBus: It has the calls of the trait `I2c` of `embedded-hal`: `read`, `write`, `write_read` and `transaction`.

::api ports/esp32/chip/src/i2c.rs Error as I2cError
- Error: Why a transfer on a bus failed.

**SPI.** Its test passes on the ESP32 with nothing connected. No real device was tried. [A device on SPI](../../sdk/devices.md#a-device-on-spi) shows it in use.

::api ports/esp32/kernel/src/spi.rs SpiDevice

::api ports/esp32/kernel/src/spi.rs ThreadSpi
- ThreadSpi: It has the calls of the trait `SpiDevice` of `embedded-hal`: `read`, `write`, `transfer`, `transfer_in_place` and `transaction`. The chip select is low from the start of a transaction to its end. The thread sleeps while others have the bus, and while a piece of up to 64 bytes takes longer than 20 us.

::api ports/esp32/chip/src/spi.rs Error as SpiError

::api ports/esp32/kernel/src/spi.rs SpiBus
- new: The board module calls it, so a program does not have to.
::api crates/auris/src/wiring/one_wire.rs OneWire

::api ports/esp32/kernel/src/one_wire.rs ThreadOneWire

::api crates/one-wire/src/lib.rs Bus as OneWireTrait

::api crates/one-wire/src/lib.rs Search as OneWireSearch

::api crates/one-wire/src/lib.rs Address as OneWireAddress

::api crates/one-wire/src/lib.rs Error as OneWireError

**Pins.** The devices above are made of these. They are public so that the board module can name them. A program has [no way to a pin by its number](../../sdk/board-module.md#no-pins-by-number).

::api ports/esp32/chip/src/pin.rs Input
- new: `pull` says what the pin reads while nothing drives it.

::api ports/esp32/chip/src/pin.rs Output

::api ports/esp32/chip/src/pin.rs Pull
- Pull: A weak resistor inside the chip, up or down, or none.

::api ports/esp32/kernel/src/adc.rs AnalogPin
