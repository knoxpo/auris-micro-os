---
description: Use devices by their name instead of pin numbers, with a module made from the board file.
branch: main
code:
  - crates/auris/src/lib.rs
  - crates/auris/src/wiring.rs
  - crates/macros/src/lib.rs
  - examples/esp32/buttons/src/main.rs
---

# The board module

`auris::board!()` turns the [board file](../boards/board-files.md) of a project into a Rust module. The program then names a device, never a pin.

```rust
auris::board!();

fn ring(cx: ThreadCx) -> ! {
    let mut board = board::Board::take().expect("only this thread takes the board");
    board.light.set(true);
    // ...
}
```

- Use `board!` once, at the top of the program.
- `Board::take` sets up the pins, with every output switched off. Only the first call gets the board, and later ones get `None`.
- `board::Board` has one field for each bus and device in the board file. A device that is not in the file does not compile.
- A wrong board file does not compile either. The message has the file, the line and the reason.

## The types

Each device comes with the driver that the board file names. A serial line and a 1-Wire bus are fields too. The types are in `auris::wiring`.

| Type | What it does |
|---|---|
| `Button` | Reports when it is pressed, held for long, and let go |
| `Light` | On or off |
| `Indicator` | A light that stands for a pump or a valve on a test bench |
| `DistanceSensor` | Measures how far away something is |
| `VoltageInput` | Measures a voltage |
| `I2cDevice` | Any other device on an I2C bus, with a driver from your program |
| `SpiDevice` | Any other device on an SPI bus, with a driver from your program |
| `PwmOutput` | On for a part of each period, such as for a fan or a servo |
| `PulseInput` | Measures how long a pin is high and low |
| `TemperatureSensor` | Measures a temperature with a DS18B20 |
| `OneWire` | A 1-Wire bus, for any device on it |
| `Uart` | A device on a [serial line](../drivers/serial-lines.md) |

[Devices](devices.md) shows how to use each of them.

A device with a [driver from a package](../drivers/device-classes.md#a-driver-from-a-package) has a type of its own, such as `board::lamp::Device` for the device `lamp`. It gives a thread the traits of its kind of device with `in_thread`, and an async task with `in_task`.

## Threads and devices

A thread owns the device and passes its `&cx`, so that other threads run while the driver waits. A device can also be sent to another thread, through a [queue](../kernel/primitives.md).

## No pins by number

`auris` gives a program no pin by its number. The exceptions are the names in `auris::wiring` that start with two underscores. The macro needs them, and programs must not use them.

## What was tested

`board-test` uses the bus, the analog input and the drivers through the module. It passes on the ESP32, with nothing wired to the pins. PWM, pulses, 1-Wire, SPI and serial lines have tests of their own, which pass there too. **No real part was ever connected.**
