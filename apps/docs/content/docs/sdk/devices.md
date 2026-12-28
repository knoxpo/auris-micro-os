---
description: Buttons, lights, a distance, a voltage and any other I2C or SPI device, with the drivers that Auris brings.
branch: main
code:
  - crates/auris/src/wiring.rs
  - drivers/gpio-button/src/lib.rs
  - drivers/gpio-led/src/lib.rs
  - drivers/mock-indicator/src/lib.rs
  - drivers/vl53l0x/src/lib.rs
  - drivers/adc-voltage/src/lib.rs
  - ports/esp32/chip/src/spi.rs
  - ports/esp32/kernel/src/spi.rs
  - docs/board-files.md
---

# Devices

The [board file](../boards/board-files.md) names the driver of each device, and the [board module](board-module.md) hands the device to your program. [Devices in detail](../drivers/reference/devices.md) has every call, result and error.

**No driver has been tried with a real part yet.** They pass tests on the computer with simulated parts, and `board-test` passes on the ESP32 with nothing connected. How exact a distance or a voltage is, nobody has measured.

The examples on this page use devices named `bell`, `light`, `distance`, `battery`, `clock` and `display`.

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

## A device on SPI

**SPI has not run on the ESP32 yet.** It passes tests on the computer, with a simulated controller and simulated devices.

```toml
[buses.spi2]                    # spi2 or spi3
type = "spi"
bind = { sck = 18, mosi = 23, miso = 19 }     # mosi or miso can be left out

[devices.display]
driver = "auris-spi-device"
bind = { bus = "spi2", cs = 21 }
frequency_hz = 8000000          # 100000 to 10000000
mode = 0                        # 0 to 3, as the datasheet of the device says
```

```rust
use auris::embedded_hal::spi::SpiDevice;

let mut spi = board.display.in_thread(&cx);
let mut answer = [0; 4];
spi.transfer(&mut answer, &[0x9F])?;
```

`auris-spi-device` gives the `SpiDevice` trait of `embedded-hal` 1.0, so a driver that takes this trait works with it.

- Any number of devices can share a bus, also in different threads. Each has its own chip select `cs`, speed and mode.
- `transaction` keeps the bus and the chip select for several steps. The other calls are transactions with one step.
- The clock is never faster than `frequency_hz`. Bytes go in pieces of 64 with a short pause in between, and the most significant bit goes first.
- The thread sleeps while a piece takes longer than 20 us. That is 26 bytes or more at 10 MHz. It waits for a shorter one without letting less urgent threads run.
- While a program only reads, the device gets 0xFF.

**SPI cannot notice that a device is missing.** Such a device reads as 0xFF, or as 0x00 if a resistor pulls the line down. Read something that you know, such as the number of the model, before you trust it. The only error is `Stuck`, if the controller itself hangs. It is reset then, and the next call starts from the beginning.

The chip select is high from `Board::take` on, between two calls and after a panic. While the chip resets, only a resistor on the board keeps it high: 10 kOhm from the pin to 3.3 V.
