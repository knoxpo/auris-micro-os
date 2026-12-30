# Board files

A board file says what is wired to which pin. The build checks it, and turns it into a Rust
module, so that a program names a device and never a pin number.

Each fact has one place:

| File | Holds |
|---|---|
| `targets/<id>.toml` | What the module has: pins, buses, flash, and the faults of its chip |
| The board file | The wiring, and the target that it is for |
| `auris.toml` | The profile, its flash size if it has several, which board file the project uses, the [power service](power.md), [light sleep](../apps/docs/content/docs/sdk/light-sleep.md), [deep sleep](../apps/docs/content/docs/sdk/sleep.md), [the time of day](../apps/docs/content/docs/sdk/clock.md), what a release does with the [shell](../apps/docs/content/docs/sdk/shell.md#in-a-release), and whether packages may [run code on your computer](packages.md#packages-that-run-code-on-your-computer) |

```toml
schema = 1                      # version of this format

[board]
name = "Door bell"
target = "esp32-wroom-32"
# Optional: revision, usb_serial, and test_only = true

[buses.i2c0]                    # i2c0 or i2c1
type = "i2c"
bind = { sda = 21, scl = 22 }
frequency_hz = 100000
pull_up_ohms = 4700             # the resistors from each line to 3.3 V

[devices.light]                 # any name in small letters
driver = "auris-gpio-led"
bind = { output = 23 }

[devices.distance]
driver = "auris-vl53l0x"
bind = { bus = "i2c0" }
address = 0x29

[devices.bell]
driver = "auris-gpio-button"
bind = { input = 32 }           # the button is between this pin and ground
active_low = true
pull = "up"
```

An unknown or misspelled setting is an error, and so is a wrong `schema`.

## In a program

```rust
auris::board!();

fn ring(cx: ThreadCx) -> ! {
    let mut board = board::Board::take().expect("only this thread takes the board");
    board.light.set(true);
    // ...
}
```

`Board::take` sets up the pins, with every output switched off. Only the first call gets the board.
Using a device that is not in the file does not compile. The types are in `auris::wiring`.
A program without `board!` also works, but then only `auris build` checks the board file.
`board!` refuses the same files, but only `auris build` shows warnings. It shows them together with
any problems, and its JSON has them as `warnings`, also when a later step fails.

Each device has the driver that the file names. A thread owns the device and passes its `&cx`, so
that other threads run while the driver waits. A device can also be sent to another thread, through a
`Queue`.

### Buttons

```rust
use auris::wiring::ButtonEvent;

if board.bell.next(&cx, Deadline::NEVER) == Ok(ButtonEvent::Pressed) { /* ... */ }
```

`next` sleeps until the button is `Pressed`, `LongPressed` or `Released`. A thread with several
buttons calls `poll` on each of them every 5 ms instead. A button that is held or stuck at the start
does nothing until it was let go once. A press counts once the contact has been steady for
`debounce_ms`. Nothing uses the edge interrupt yet, so a button always costs a look every 5 ms.

### Lights

`set(true)` and `set(false)`, and `is_on()` for what was set last. `auris-mock-indicator` stands for a
pump or a valve on a test bench. **It is only for a light.** Nothing here makes it safe to connect a
real pump, valve or motor.

When a light is off:

| | What keeps it off |
|---|---|
| From `Board::take` on | The driver, until the program switches it on |
| After an exception | The runtime, before it prints anything. If that itself fails, the chip resets |
| After a panic | The first thing that the panic handler does. A program that brings its own panic handler has to do it there |
| While the chip resets, until `Board::take` | **Only a resistor on the board**, because no software can drive the pin then. For a light that is on when the pin is high, 10 kOhm from the pin to ground |
| If the thread that owns it ends | Nothing for a status light. A stand-in for a pump or a valve goes off when it is dropped, but `cx.exit()` drops nothing. Switch it off first |
| If the program hangs | Nothing. The pin stays as it is. The watchdog runs only for the first 5 seconds of a program, unless the program has a [supervisor](../apps/docs/content/docs/sdk/supervisor.md). Then it resets the chip |

There is no brightness. For that, use [PWM](#pwm).

### A distance

```rust
match board.distance.measure(&cx) {
    Ok(reading) => println!("{} mm", reading.value.millimeters),
    Err(error) => println!("no distance: {error:?}"),
}
```

It takes about 40 ms. There is a distance or an error, never a number that stands for "nothing". A
missing sensor and a stuck bus are `Bus`, another device at the address is `WrongModel`, and a sensor
that does not finish within half a second is `Timeout`. If the light did not come back well enough, it
is `NoDistance` with the reason. After any error, the next call starts from the beginning, so a sensor
that was plugged in again works. `reading.at` is when it was measured.

The datasheet of the VL53L0X does not say how to measure. The few register numbers here are facts from
ST's own C code, which has a BSD licence, and [the driver](../drivers/vl53l0x/src/lib.rs) says which
file each comes from. It leaves out ST's unexplained settings, the self-calibration, and an unexplained
sequence of seven writes before each start, so **the range and accuracy in the datasheet are not
promised**. Compare it with a ruler before a program relies on it.

### A voltage

`board.battery.measure(&cx)` reads the pin 16 times and gives the average in millivolts. The pin
itself has to be between 0.15 and about 2.2 V. Outside that, there is an error and no number.
A higher voltage needs two resistors, and the driver multiplies:

```toml
[devices.battery]
driver = "auris-adc-voltage"
bind = { input = 34 }
upper_ohms = 100000             # from the voltage to the pin
lower_ohms = 100000             # from the pin to ground
calibration = "boards/calibration.toml"     # optional
```

**The pin must never get more than 3.3 V.** With two resistors of 100 kOhm, 4.2 V become 2.1 V. Put
100 nF from the pin to ground, because so large resistors charge the ADC slowly.

Resistors and ADC can both be several percent off. To correct that for one board, leave out
`calibration`, apply two voltages that are far apart, and write down what the program reports and what
a multimeter shows:

```toml
schema = 1

[low]
reported_mv = 3012
measured_mv = 3050

[high]
reported_mv = 4118
measured_mv = 4180
```

These numbers belong to one board, so another one needs its own file. `reading.value.calibrated` says
whether there was one. The result is a voltage and not how full a battery is. The
[power service](power.md) can say whether it is enough.

### PWM

```rust
use auris::embedded_hal::pwm::SetDutyCycle;

board.fan.set_duty_cycle_percent(40)?;
```

`auris-pwm` switches a pin on for a part of each period, for a fan, a servo or the brightness of a light. It is
off from `Board::take` on, once it is dropped, and after a panic. A new duty counts from the next period on, and
0 at once. `frequency_millihertz()` says what the hardware really does, which is at most 0.2 % beside
`frequency_hz`. **If the program hangs, the output goes on.** Nothing here makes it safe to connect a heater
or a motor that can hurt somebody.

While the chip restarts after a panic, a weak pull inside it keeps pins 0, 2, 4, 12 to 15, 25 to 27, 32 and 33
off. All other pins need a resistor for that, and after power comes on or a reset by the watchdog, so do these:
10 kOhm from the pin to the level that is off.

### Pulses

```rust
let mut buffer = [Pulse::default(); 100];
let pulses = board.remote.capture(&cx, &mut buffer, deadline)?;     // one whole signal
let wave = board.speed.measure(&cx, deadline)?;                     // one that repeats
```

`auris-pulse-input` measures how long a pin is high and low. `capture` waits for a signal, which is over when the
level has not changed for `longest_us`. `measure` is for a signal that repeats, and gives its average high and
low time, period and frequency. The thread sleeps until then. Without a signal, or without its end, there is
`TimedOut`. If levels were lost, there is `TooLong` and never a part of the signal. Between two calls
nothing is measured, so check the start of a signal.

### A temperature, and 1-Wire

```rust
match board.room.measure(&cx) {
    Ok(reading) => println!("{} thousandths of a degree", reading.value.millicelsius),
    Err(error) => println!("no temperature: {error:?}"),
}
```

`auris-ds18b20` is for the sensor DS18B20 with its own power line. It takes up to 750 ms, and the thread sleeps. With
several devices on a bus, use `measure_at` with the address of the sensor. `OneWireSearch` finds the addresses.

`board.onewire0.in_thread(&cx)` gives a thread the whole bus for a device without a driver here, with `reset`, `write`
and `read` of `OneWireTrait`. Other threads wait until it is dropped.

### Any other device on a bus

```rust
use auris::embedded_hal::i2c::I2c;

let mut i2c = board.clock.bus.in_thread(&cx);
i2c.write(board.clock.address, &[0])?;
```

`auris-i2c-device` gives the bus with the `I2c` trait of `embedded-hal`, so a driver that takes this
trait works with it. Any number of devices, also in different threads, can use one bus. A transaction
waits until those of other threads are done, and the thread sleeps meanwhile. Use `write_read` or
`transaction` for steps that belong together, because another thread can come in between two calls.
An error frees the bus for the next device, if whatever blocks it lets go.

### A serial line

```toml
[buses.uart1]                   # uart1 or uart2
type = "uart"
bind = { tx = 17, rx = 16 }     # tx goes to the device, rx comes from it. One of them is enough
baud = 9600                     # 300 to 921600
parity = "none"                 # or "even" or "odd". "none" if it is not there
stop_bits = 1                   # or 2. 1 if it is not there
```

```rust
board.uart1.write(&cx, b"hello", deadline)?;
let count = board.uart1.read(&cx, &mut buffer, deadline)?;      // at least one byte
```

A serial line has one device at the other end, so there is no `[devices]` for it: the module has the
port itself. A byte has 8 bits. UART0 is the console, and no board file can name it.

The port receives from `Board::take` on, also while flash is written, and up to 512 bytes wait for the
program. `write` returns when the hardware has all bytes, and `flush` waits until the last bit has left.
The thread sleeps meanwhile.

If input was lost or damaged, `read` first returns the bytes before that place, then
`UartError::Lost` once, and then the bytes behind it. The error says how much is missing: `buffer_full`,
`fifo_full` and `damaged`, as in [the page about serial lines](../apps/docs/content/docs/drivers/serial-lines.md).
For code that takes the traits of `embedded-io`, there is `board.uart1.in_thread(&cx, limit)`. The limit is
for each single `read`, `write` and `flush`, and `read_exact` and `write_all` make several of them.

**`uart-test` passes on the ESP32, with the two ports joined inside the chip. No real device was tried yet.**

### Not proven on the board yet

- The [serial lines](#a-serial-line) with a real device.
- The drivers with real parts. They pass tests on the host with simulated parts, and `board-test`
  passes on the ESP32 with nothing connected. [`bench`](../examples/esp32/bench) names every part
  as missing there.
- I2C with any real device, and how exact a distance or a voltage is.
- SPI with any real device. `spi-test` passes on the ESP32 with nothing connected.
- PWM, pulse inputs and 1-Wire with real parts. `scripts/run.sh pulse-test 60 "pulse tests done"` passes on the
  ESP32, with nothing connected.
- All of these at once with real parts. `scripts/run.sh io-test 120 "io tests done"` passes on the ESP32, with nothing
  connected. The device on I2C is pretended there.
- Any of these beside the radio with real parts. `scripts/run.sh radio-io-test 480 "radio io tests done"` passes
  on the ESP32 with UART, SPI, pulse inputs and 1-Wire, with nothing connected.

The [roadmap](roadmap.md) says what is missing, and [bench.md](bench.md) how to wire a board with
all of these devices.

## Pins by number

`auris` gives a program no pin by its number. The exceptions are the names in `auris::wiring` that
start with two underscores. The macro needs them, and programs must not use them.

## Drivers

Each driver is a package in [drivers/](../drivers) that knows no chip, no pin and no kernel, only the
traits of `embedded-hal` 1.0 and, for 1-Wire, of [auris-one-wire](../crates/one-wire). `auris-i2c-device`,
`auris-spi-device`, `auris-pwm` and `auris-pulse-input` are part of the system instead. `auris::wiring`
connects them. Every program compiles all of them, and the linker keeps those that the board file names. The
pins of I2C, SPI, 1-Wire and a voltage are set up when they are first used. The others are set up by
`Board::take`.

| Driver | `bind` | Settings | Type |
|---|---|---|---|
| `auris-gpio-button` | `input` | `active_low`, `pull` (`"up"`, `"down"`, `"none"`), `debounce_ms` (50), `long_press_ms` (1000, or 0 for never), `wake`, `edge_interrupt` | `Button` |
| `auris-gpio-led` | `output` | `active_low`, `in_sleep` (`"off"`, `"keep"`) | `Light` |
| `auris-mock-indicator` | `output` | `active_low`, `in_sleep` | `Indicator` |
| `auris-vl53l0x` | `bus` | `address`, required, always `0x29` | `DistanceSensor` |
| `auris-adc-voltage` | `input` | `upper_ohms` and `lower_ohms`, `calibration` | `VoltageInput` |
| `auris-ds18b20` | `bus`, of the type `one-wire` | None | `TemperatureSensor` |
| `auris-pwm` | `output` | `frequency_hz`, required, 10 to 40,000, `active_low` | `PwmOutput` |
| `auris-pulse-input` | `input` | `pull`, `longest_us` (20,000), 10 to 98,000 | `PulseInput` |
| `auris-i2c-device`, for any other, with a driver from the program | `bus` | `address`, required, `0x08` to `0x77` | `I2cDevice` |
| `auris-spi-device`, for any other on SPI, with a driver from the program | `bus`, `cs` | `frequency_hz`, required, 100,000 to 10,000,000, and `mode` (0) | `SpiDevice` |

### Drivers from packages

`driver` can also be a package that the project's `Cargo.toml` names, if its driver is made for [version 2 of the
driver interface](packages.md#drivers-for-board-files):

```toml
[devices.room]
class = "sensor.light.v1"       # optional: the kind of device that this place needs
driver = "acme-lux"
bind = { bus = "i2c0" }
address = 0x23                  # one that the driver names
gain = "double"                 # an option of the driver
```

- `class` is an [interface](packages.md#interfaces). The driver has to provide it, or Auris has to be able to make it
  from what the driver provides: a strip or a bank of lights can be one light. Without `class`, the program gets
  everything that the driver provides and Auris knows. `class` also works with the drivers in the table above.
- The other settings are those of the bindings and options in the `Cargo.toml` of the driver: `address` for I2C,
  `frequency_hz` (10 to 40,000) for PWM, `active_low` for outputs and `pull` for inputs. If a device has several pins of one
  kind, they share the setting.
- Everything that is wrong with such a device is reported at once.

In the board module, the device has the type `board::room::Device`. `in_thread(&cx)` gives the traits of its class,
`in_task()` the same for an async task, and `part_in_thread(&cx)` the driver itself, of the type `board::room::Part`.
[Kinds of devices](../apps/docs/content/docs/drivers/device-classes.md) shows them in use.

Only Cargo knows where a package is. So for a board file with such a driver, `auris` and `board!` ask `cargo metadata`,
which runs nothing of a package. `auris build` may download packages for that. All others use no network and leave
`Cargo.lock` as it is, so before the first build they say that the packages cannot be found.

### 1-Wire

A 1-Wire bus is a bus in the board file, `onewire0` or `onewire1`:

```toml
[buses.onewire0]
type = "one-wire"
bind = { data = 4 }
pull_up_ohms = 4700             # the resistor from the line to 3.3 V
```

There can be 8 PWM outputs with 4 different frequencies, 2 pulse inputs and 2 1-Wire buses.

`wake` and `in_sleep` belong to [deep sleep](../apps/docs/content/docs/sdk/sleep.md), and only some pins can do
it: 4, 13, 14, 25 to 27, 32 and 33 for both, and 34, 35, 36 and 39 for `wake` alone. `auris build` refuses any
other, and too many buttons to ground. Without `[services.sleep]` in `auris.toml`, they do nothing. A device can also
[sleep by itself](../apps/docs/content/docs/sdk/sleep-schedules.md), which is set in `auris.toml` alone. In
[light sleep](../apps/docs/content/docs/sdk/light-sleep.md) every button wakes the device, and outputs stay as they are.

## Checks

`auris board check` runs these checks without a compiler and without a board, and
`auris board check <file>` checks one board file, also outside a project. `auris explain HW-001` prints
the long version of a code. `auris inspect pins` shows which pins are free, and `auris board init`
starts another board file.

A message looks like this:
`boards/device.toml:10: HW-001: output of light has to drive GPIO34, which is only an input, so use
another pin, such as GPIO4`.

| Code | Refuses |
|---|---|
| HW-001 | An output, a bus or a pull on a pin that is only an input |
| HW-002 | A pin that belongs to the flash |
| HW-003 | A pin that is used twice, or by the serial console |
| HW-004 | Two devices with the same address on one bus |
| HW-005 | An analog input on ADC2, also without the radio |
| HW-006 | Two edge interrupts in one group of pins, which chip fault 3.14 does not allow |
| HW-007 | A binding that is missing or of the wrong kind, or a pin that the module does not have |
| HW-008 | A driver, bus or profile that does not fit the target, a [package](packages.md) that does not fit the target or the profile, or an address that the device cannot have |
| HW-009 | Pull-up resistors that are too low or too high for the bus |
| HW-010 | More PWM outputs, PWM frequencies or pulse inputs than the chip has |
| HW-101 | Only warns: a pin that decides how the chip starts |
| HW-102 | Only warns: an input on a pin that chip fault 3.11 disturbs, on a board that uses the ADC or with a signed shell in a release |
| HW-103 | Only warns: a bus without `pull_up_ohms` |

Each has at least one example that passes and one that fails, in [its tests](../tools/board/tests/checks).

The radio blocks ADC2, and no driver supports it. That is why HW-005 refuses it for now, also in a
program without the radio.

For HW-009, `pull_up_ohms` is what all resistors on one line are together. Two of 10 kOhm side by
side are 5 kOhm. The pull-ups inside the chip are about 45 kOhm, which is too weak for a bus. The
limits are 1000 to 23,500 ohm up to 100 kHz, and 1000 to 7000 ohm above. They come from the I2C
standard, for a bus with 50 pF. Longer wires need lower values than the check asks for. A 1-Wire bus needs
1000 to 5100 ohm.

## Not checked yet

- Whether a driver really uses an edge interrupt. HW-006 believes the setting `edge_interrupt`.
- A driver from a package with a real part. That was only simulated. An editor was not tried either.
- Whether the resistors are really there, and how long the wires are.
- Whether the two resistors of a voltage keep the pin below 3.3 V, and whether a calibration belongs to
  this board.
- `test_only` boards in a release, because there is no release build yet.
- Whether a finger on a button wakes a real chip from deep sleep. On the ESP32, a resistor inside the chip did it,
  with both levels, on GPIO4.
