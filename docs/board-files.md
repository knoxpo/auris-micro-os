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

`auris` gives a program no pin by its number. The exceptions are the names in `auris::wiring` that
start with two underscores. The macro needs them, and programs must not use them.

## Drivers

**These drivers do not exist yet.** For now the names only say what a device needs, and the module
hands out exactly that: pins with the traits of `embedded-hal` 1.0, and the settings. The program
has to act on the settings itself. The pins of buses and analog inputs are not set up, because
their drivers will do that. Until then, a program can only ask for their numbers.

| Driver | `bind` | Settings | Type |
|---|---|---|---|
| `auris-gpio-button` | `input` | `active_low`, `pull` (`"up"`, `"down"`, `"none"`), `debounce_ms` (50), `wake`, `edge_interrupt` | `Button` |
| `auris-gpio-led` | `output` | `active_low` | `Switch` |
| `auris-mock-indicator` | `output` | `active_low` | `Switch` |
| `auris-vl53l0x` | `bus` | `address`, required | `I2cDevice` |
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
| HW-005 | An analog input on ADC2 while the radio is on |
| HW-006 | Two edge interrupts in one group of pins, which chip fault 3.14 does not allow |
| HW-007 | A binding that is missing or of the wrong kind, or a pin that the module does not have |
| HW-008 | A driver, bus or profile that does not fit the target |
| HW-101 | Only warns: a pin that decides how the chip starts |
| HW-102 | Only warns: an input on a pin that chip fault 3.11 disturbs, on a board that uses the ADC |

Each has an example that passes and one that fails, in [its tests](../tools/board/tests/checks).

`[services.ble]` in `auris.toml` counts as the radio for HW-005. The service itself does not work
yet, so the build refuses it anyway.

## Not checked yet

- Whether a driver really uses an edge interrupt. HW-006 believes the setting `edge_interrupt`.
- What a driver from a package needs. The list above is part of Auris until drivers are packages.
- The calibration of a voltage. It has no format, so there is no setting for it.
- `test_only` boards in a release, because there is no release build yet.
- Whether `wake` works on the pin. That needs the power service.
