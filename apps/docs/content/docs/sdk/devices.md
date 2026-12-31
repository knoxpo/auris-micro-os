---
description: Buttons, lights, a distance, a voltage, a temperature, PWM, pulses, serial lines and any other I2C or SPI device, with the drivers that Auris brings.
branch: main
code:
  - crates/auris/src/wiring.rs
  - crates/auris/src/wiring/pwm.rs
  - crates/auris/src/wiring/pulse.rs
  - crates/auris/src/wiring/one_wire.rs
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

**No driver has been tried with a real part yet.** They pass tests on the computer with simulated parts, and `board-test` passes on the ESP32 with nothing connected. How exact a distance or a voltage is, nobody has measured. PWM, pulses, 1-Wire and SPI pass their own tests on the ESP32, alone and all at once, also with nothing connected.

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
- A button costs a look every 5 ms. With [light sleep](light-sleep.md), `next` does not look while the button is at rest, and the button wakes the device. With `wake = true`, a button can wake it from [deep sleep](sleep.md).

## Lights

`set(true)` and `set(false)` switch it, and `is_on()` says what was set last. There is no brightness. For that, use [PWM](#pwm), or [a light on a PWM output](../drivers/device-classes.md#a-light-with-a-brightness).

A program that should work with any light uses [`in_thread`](../drivers/device-classes.md) instead.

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

## PWM

```rust
use auris::embedded_hal::pwm::SetDutyCycle;

board.fan.set_duty_cycle_percent(40)?;
```

The output is on for a part of each period. That sets the speed of a fan, the angle of a servo or the brightness of a light. The board file names the frequency:

```toml
[devices.fan]
driver = "auris-pwm"
bind = { output = 25 }
frequency_hz = 25000
```

- 10 Hz to 40 kHz. The real frequency is at most 0.2 % beside it, and `frequency_millihertz()` says what it is.
- A new duty counts from the next period on. Only 0 is off at once, so it can cut a pulse short.
- If the duty changes several times within a period, the last one counts. The manual of the chip does not promise that, but the ESP32 did it in the test.
- 0 and the maximum are a steady level.
- There are 8 outputs, with 4 different frequencies. The build refuses more.

It is off from `Board::take` on, once the program drops it, and after a panic. **If the program hangs, it goes on** until the watchdog restarts the chip, if there is one. Nothing here makes it safe to connect a heater or a motor that can hurt somebody.

While the chip restarts, no output drives its pin. What holds it then depends on the pin:

| Pin | After a panic, for about 0.2 s, until `Board::take` | After power comes on, or a reset by the watchdog or the reset pin |
|---|---|---|
| 0, 2, 4, 12 to 15, 25 to 27, 32 and 33 | A weak pull inside the chip, towards off. Watched during a restart on 4 and 12 to 15 only | Only a resistor on the board |
| 5, 16 to 19 and 21 to 23 | Only a resistor on the board | Only a resistor on the board |

So use a resistor from the pin to the level that is off, 10 kOhm for example, wherever it matters. The pull inside the chip is about 45 kOhm, so a part that pulls harder wins. On the ESP32, `panic-test` panicked with eight outputs on, with nothing connected. It did so after a panic in a program with crash records, in one without them, with all interrupts masked, and after an exception. Each output was off within 46 us, and none that can be watched went on again before the next start had it. That was tried on pins 4, 12 to 15 and 25 to 27. Pins 25 to 27 cannot be watched during the restart. They were off when the next start began, which says little for 25 and 27: with nothing connected, they read low with or without the pull. Pins 0, 2, 32 and 33 were not tried. For all that were not watched, what the table says comes from the design of the chip.

## Pulses

```rust
use auris::wiring::Pulse;

let mut buffer = [Pulse::default(); 100];
let deadline = Deadline::at(cx.now() + Duration::from_millis(5000));
for pulse in board.remote.capture(&cx, &mut buffer, deadline)? {
    println!("{} for {} us", if pulse.high { "high" } else { "low" }, pulse.us());
}
```

This is for a remote control, or for the echo of a distance sensor. A signal starts with its first change, and is over when the level has not changed for `longest_us` of the board file. The hardware measures, so interrupts and other threads change nothing, and the thread sleeps.

For a signal that repeats, such as the speed signal of a fan, `measure` gives the average:

```rust
let wave = board.speed.measure(&cx, deadline)?;
println!("{} Hz", wave.millihertz() / 1000);
```

```toml
[devices.remote]
driver = "auris-pulse-input"
bind = { input = 27 }
pull = "up"
longest_us = 12000              # the longest level inside a signal
```

| Error | Means |
|---|---|
| `TimedOut` | No signal came, or it did not end by the deadline |
| `TooLong` | It had more than 255 levels, or more than the buffer holds. There is never a part of a signal |

`longest_us` is 10 to 98,000, and 20,000 if it is not there. A smaller one measures finer: up to 384 the step is 12.5 ns, and at 98,000 it is 3 us. Pulses below 1 us are taken for noise. Between two calls nothing is measured, so a program has to check the start and the length of what it gets. There can be two pulse inputs.

## A temperature

```rust
match board.room.measure(&cx) {
    Ok(reading) => println!("{} thousandths of a degree", reading.value.millicelsius),
    Err(error) => println!("no temperature: {error:?}"),
}
```

This is for the sensor DS18B20 on a 1-Wire bus. It takes up to 750 ms, and the thread sleeps meanwhile. The sensor needs its own power line.

```toml
[buses.onewire0]                # onewire0 or onewire1
type = "one-wire"
bind = { data = 4 }
pull_up_ohms = 4700             # the resistor from the line to 3.3 V

[devices.room]
driver = "auris-ds18b20"
bind = { bus = "onewire0" }
```

There is a temperature or an error. A sensor that lost its power says 85 degrees by itself, and the driver reports `Restarted` instead.

With several devices on one bus, each has an address of its own, which nobody can read from the outside. A search finds them, and `measure_at` takes one:

```rust
use auris::wiring::OneWireSearch;

let mut search = OneWireSearch::new();
let mut bus = board.onewire0.in_thread(&cx);
while let Some(address) = search.next(&mut bus)? {
    println!("{address:?}");
}
```

`in_thread` gives this thread the whole bus until it is dropped, and other threads wait. So drop it before `measure`: a thread that asks for the bus twice panics. With the trait `OneWireTrait`, the same value has `reset`, `write` and `read` for a device that has no driver here.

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

**No real device was tried on SPI yet.** Its test passes on the ESP32 with nothing connected, where the chip hears what it sends.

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
- Each piece takes about 16 us of the processor. For 1000 bytes in both directions, that is 0.4 % of the time at 100 kHz and 27 % at 10 MHz.
- While a program only reads, the device gets 0xFF.

**SPI cannot notice that a device is missing.** Such a device reads as 0xFF, or as 0x00 if a resistor pulls the line down. Read something that you know, such as the number of the model, before you trust it. The only error is `Stuck`, if the controller itself hangs. It is reset then, and the next call starts from the beginning.

The chip select is high from `Board::take` on, between two calls and after a panic. While the chip resets, only a resistor on the board keeps it high: 10 kOhm from the pin to 3.3 V.
