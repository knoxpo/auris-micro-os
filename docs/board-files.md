# Board files

A board file says what is wired to which pin. The build checks it, and turns it into a Rust
module, so that a program names a device and never a pin number.

Each fact has one place:

| File | Holds |
|---|---|
| `targets/<id>.toml` | What the module has: pins, buses, flash, and the faults of its chip |
| The board file | The wiring, and the target that it is for |
| `auris.toml` | The profile, and which board file the project uses |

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
```

An unknown or misspelled setting is an error, and so is a wrong `schema`.

## In a program

```rust
use auris::embedded_hal::digital::OutputPin;

auris::board!();

fn ring(cx: ThreadCx) -> ! {
    let mut board = board::Board::take().expect("only this thread takes the board");
    let _ = board.light.output.set_high();
    // ...
}
```

`Board::take` sets up the pins, with every output switched off. Only the first call gets the board.
Using a device that is not in the file does not compile. The types are in `auris::wiring`.
A program without `board!` also works, but then only `auris build` checks the board file.
`board!` refuses the same files, but only `auris build` shows warnings. It shows them together with
any problems, and its JSON has them as `warnings`, also when a later step fails.

### A bus

```rust
use auris::embedded_hal::i2c::I2c;

let mut i2c = board.distance.bus.in_thread(&cx);
i2c.write(board.distance.address, &[0])?;
```

`in_thread` gives the bus with the `I2c` trait of `embedded-hal`, so a driver that takes this trait
works with it. Any number of devices, also in different threads, can use one bus. A transaction waits
until those of other threads are done, and the thread sleeps meanwhile. Use `write_read` or
`transaction` for steps that belong together, because another thread can come in between two calls.
An error frees the bus for the next device, if whatever blocks it lets go.

### A voltage

`board.battery.input.millivolts(&cx)` measures once, in millivolts on the pin, from 0.15 to about
2.2 V. Above and below that, it returns an error and no number. A higher voltage needs two resistors
that divide it, and the program has to multiply.

### Not proven on the board yet

- What a shared bus and a voltage do in a program, because `board-test` and `bus-test` have not run
  since they were added.
- The I2C error for a device that does not answer. The first try reported a wrong one, and the
  correction has not run on the ESP32.
- I2C with any real device, and how exact a voltage is.

The [roadmap](roadmap.md) says what is missing.

## Pins by number

`auris` gives a program no pin by its number. The exceptions are the names in `auris::wiring` that
start with two underscores. The macro needs them, and programs must not use them.

## Drivers

**These drivers do not exist yet.** For now the names only say what a device needs, and the module
hands out exactly that: pins and buses with the traits of `embedded-hal` 1.0, voltages, and the
settings. The program has to act on the settings itself. The pins of a bus or a voltage are set up
when they are first used.

| Driver | `bind` | Settings | Type |
|---|---|---|---|
| `auris-gpio-button` | `input` | `active_low`, `pull` (`"up"`, `"down"`, `"none"`), `debounce_ms` (50), `wake`, `edge_interrupt` | `Button` |
| `auris-gpio-led` | `output` | `active_low` | `Switch` |
| `auris-mock-indicator` | `output` | `active_low` | `Switch` |
| `auris-vl53l0x` | `bus` | `address`, required, always `0x29` | `I2cDevice` |
| `auris-i2c-device`, for any other, with a driver from the program | `bus` | `address`, required, `0x08` to `0x77` | `I2cDevice` |
| `auris-adc-voltage` | `input` | | `AnalogInput` |

## Checks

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
| HW-008 | A driver, bus or profile that does not fit the target, or an address that the device cannot have |
| HW-009 | Pull-up resistors that are too low or too high for the bus |
| HW-101 | Only warns: a pin that decides how the chip starts |
| HW-102 | Only warns: an input on a pin that chip fault 3.11 disturbs, on a board that uses the ADC |
| HW-103 | Only warns: a bus without `pull_up_ohms` |

Each has at least one example that passes and one that fails, in [its tests](../tools/board/tests/checks).

The radio blocks ADC2, and no driver supports it. That is why HW-005 refuses it for now, also in a
program without the radio.

For HW-009, `pull_up_ohms` is what all resistors on one line are together. Two of 10 kOhm side by
side are 5 kOhm. The pull-ups inside the chip are about 45 kOhm, which is too weak for a bus. The
limits are 1000 to 23,500 ohm up to 100 kHz, and 1000 to 7000 ohm above. They come from the I2C
standard, for a bus with 50 pF. Longer wires need lower values than the check asks for.

## Not checked yet

- Whether a driver really uses an edge interrupt. HW-006 believes the setting `edge_interrupt`.
- What a driver from a package needs. The list above is part of Auris until drivers are packages.
- Whether the resistors are really there, and how long the wires are.
- The calibration of a voltage. It has no format, so there is no setting for it.
- `test_only` boards in a release, because there is no release build yet.
- Whether `wake` works on the pin. That needs the power service.
