---
description: Describe what is wired to which pin, in a file that the build checks.
branch: phase/3-boards-and-sdk
code:
  - docs/board-files.md
  - tools/board/src/lib.rs
  - tools/board/src/drivers.rs
  - targets/esp32-wroom-32.toml
---

# Board files

A board file says what is wired to which pin. The build [checks it](checks.md) and turns it into [a module](../sdk/board-module.md) for the program.

Each fact has one place:

| File | Holds |
|---|---|
| `targets/<id>.toml` | What the module has: pins, buses, flash, and the faults of its chip |
| The board file | The wiring, and the target that it is for |
| `auris.toml` | The profile, and which board file the project uses |

```steps From a file to a device in your program
# You describe the wiring | In the board file
# The build reads the target | Which pins there are, and what is special about them
# * It checks every pin and bus
- [Checks](checks.md): A mistake stops the build, with the file, the line and the reason.
# It writes a Rust module
- [The board module](../sdk/board-module.md): One field for each device.
# Your program names the device | board.light, and never GPIO23
```

## An example

```toml
schema = 1                      # version of this format

[board]
name = "Door bell"
target = "esp32-wroom-32"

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

`[board]` can also have `revision`, `usb_serial`, and `test_only = true`. An unknown or misspelled setting is an error, and so is a wrong `schema`.

## Drivers

**The drivers with these names are in development.** For now, a name only says what a device needs, and the module hands out exactly that.

| Driver | `bind` | Settings | Type in the module |
|---|---|---|---|
| `auris-gpio-button` | `input` | `active_low`, `pull`, `debounce_ms`, `wake`, `edge_interrupt` | `Button` |
| `auris-gpio-led` | `output` | `active_low` | `Switch` |
| `auris-mock-indicator` | `output` | `active_low` | `Switch` |
| `auris-vl53l0x` | `bus` | `address`, required | `I2cDevice` |
| `auris-adc-voltage` | `input` | | `AnalogInput` |

- `pull` is `"up"`, `"down"` or `"none"`. Without it, there is none.
- `debounce_ms` is 50 if it is not there, and at most 1000.
- `address` is from `0x08` to `0x77`.
- A bus needs `frequency_hz`, from 10,000 to 400,000.
- The other settings are `false` if they are not there.

## Who checks

`auris build` and `board!` refuse the same files. Only `auris build` shows warnings. A program without `board!` also works, but then only `auris build` checks its board file.
