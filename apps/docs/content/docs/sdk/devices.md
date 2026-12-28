---
description: Buttons, lights, a distance, a voltage and any other I2C device, with the drivers that Auris brings.
branch: main
code:
  - crates/auris/src/wiring.rs
  - drivers/gpio-button/src/lib.rs
  - drivers/gpio-led/src/lib.rs
  - drivers/mock-indicator/src/lib.rs
  - drivers/vl53l0x/src/lib.rs
  - drivers/adc-voltage/src/lib.rs
  - docs/board-files.md
---

# Devices

The [board file](../boards/board-files.md) names the driver of each device, and the [board module](board-module.md) hands the device to your program. [Devices in detail](../drivers/reference/devices.md) has every call, result and error.

**No driver has been tried with a real part yet.** They pass tests on the computer with simulated parts, and `board-test` passes on the ESP32 with nothing connected. How exact a distance or a voltage is, nobody has measured.

The examples on this page use devices named `bell`, `light`, `distance`, `battery` and `clock`.

## Buttons

```rust
use auris::wiring::ButtonEvent;

if board.bell.next(&cx, Deadline::NEVER) == Ok(ButtonEvent::Pressed) {
    // ...
}
```

`next` sleeps until the button is `Pressed`, `LongPressed` or `Released`. A thread with several buttons calls `poll` on each of them every 5 ms instead, which is `Button::POLL`.

- A press counts once the contact has been steady for `debounce_ms`.
- A button that is held or stuck at the start does nothing until it was let go once.
- A button costs a look every 5 ms. The drivers use neither the edge interrupt nor the wake-up from sleep yet.

## Lights

`set(true)` and `set(false)` switch it, and `is_on()` says what was set last. There is no brightness.

`Indicator` works the same and stands for a pump or a valve on a test bench. **It is only for a light.** Nothing here makes it safe to connect a real pump, valve or motor.

| When | What keeps a light off |
|---|---|
| From `Board::take` on | The driver, until the program switches it on |
| After a panic or an exception | The system switches all outputs off first. A program with its own panic handler has to do that itself |
| While the chip resets, until `Board::take` | Only a resistor on the board. For a light that is on when the pin is high, 10 kOhm from the pin to ground |
| If the program hangs | Nothing. The pin stays as it is |
| If the thread that owns it ends | Nothing. Switch it off first |

## A distance

```rust
match board.distance.measure(&cx) {
    Ok(reading) => println!("{} mm", reading.value.millimeters),
    Err(error) => println!("no distance: {error:?}"),
}
```

This is for the sensor VL53L0X. It takes about 40 ms, and `reading.at` is when it was measured. There is a distance or an error, never a number that stands for "nothing":

| Error | Means |
|---|---|
| `Bus` | The sensor is missing, or the bus is stuck |
| `WrongModel` | Another device has the address |
| `NotReady` | The sensor did not take its last result back |
| `Timeout` | It did not finish within half a second |
| `NoDistance` | It measured, but the light did not come back well enough. It holds the reason |

After any error, the next call starts from the beginning. So a sensor that was plugged in again is found.

The driver leaves out settings of the maker that are not explained in public. **So the range and accuracy in the datasheet are not promised.** Compare it with a ruler before a program relies on it.

## A voltage

```rust
match board.battery.measure(&cx) {
    Ok(reading) => println!("{} mV", reading.value.millivolts),
    Err(error) => println!("no voltage: {error:?}"),
}
```

It reads the pin 16 times and gives the average. The pin itself has to be between 0.15 and about 2.2 V. Outside that, there is an error and no number.

**The pin must never get more than 3.3 V.** A higher voltage needs two resistors, and the driver multiplies. The [board file](../boards/board-files.md#a-voltage) names them, and can name a calibration too. `reading.value.calibrated` says whether there was one.

The result is a voltage, and not how full a battery is.

## A device on a serial line

`board.uart1` and `board.uart2` read and write bytes. They have [a page of their own](../drivers/serial-lines.md).

## Any other device on a bus

```rust
use auris::embedded_hal::i2c::I2c;

let mut i2c = board.clock.bus.in_thread(&cx);
i2c.write(board.clock.address, &[0])?;
```

`auris-i2c-device` gives the bus with the `I2c` trait of `embedded-hal` 1.0, so a driver that takes this trait works with it.

- Any number of devices can share one bus, also in different threads. A transaction waits until those of other threads are done, and the thread sleeps meanwhile.
- Use `write_read` or `transaction` for steps that belong together. Another thread can come in between two calls.
- An error frees the bus for the next device, if whatever blocks it lets go.
