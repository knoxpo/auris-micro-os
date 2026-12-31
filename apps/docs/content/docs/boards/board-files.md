---
description: Describe what is wired to which pin, in a file that the build checks.
branch: main
code:
  - docs/board-files.md
  - tools/board/src/lib.rs
  - tools/board/src/drivers.rs
  - tools/board/src/check/outside.rs
  - targets/esp32-wroom-32.toml
---

# Board files

A board file says what is wired to which pin. The build [checks it](checks.md) and turns it into [a module](../sdk/board-module.md) for the program.

Each fact has one place:

| File | Holds |
|---|---|
| `targets/<id>.toml` | What the module has: pins, buses, flash, and the faults of its chip |
| The board file | The wiring, and the target that it is for |
| `auris.toml` | The [profile](profiles.md), its flash size if it has several, which board file the project uses, and whether packages may [run code on your computer](../cli/build.md#packages-that-it-refuses) |

## auris.toml

| Setting | For |
|---|---|
| `schema` | The version of this format, `1` |
| `[app]`: `profile`, `flash_size`, `board` | The [profile](profiles.md) and the board file |
| `build_scripts = "refuse"` | [No package runs code on your computer](../cli/build.md#packages-that-it-refuses) |
| `[tools]`: `espflash` | [The version of espflash](../cli/tools.md) |
| `[services.clock]`: `time_zone` | [The time of day](../sdk/clock.md) |
| `[services.power]`: `source`, `monitor`, `low_mv`, `enough_mv` | [The supply](../sdk/power.md) |
| `[services.shell]`: `release`, `commands` | [The shell in a release](../sdk/shell.md#in-a-release) |
| `[services.sleep]`: `mode`, `after`, `wake_every`, `wake_at`, `off_at`, `on_at`, `off_mode` | [Sleep](../sdk/sleep.md) and [schedules](../sdk/sleep-schedules.md) |

## From a file to your program

```steps From a file to a device in your program
# You describe the wiring | In the board file
# The build reads the target | Which pins there are, and what is special about them
# * It checks every pin and bus
- [Checks](checks.md): A mistake stops the build, with the file, the line and the reason.
# It writes a Rust module
- [The board module](../sdk/board-module.md): One field for each device, with its driver.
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
pull_up_ohms = 4700             # the resistors from each line to 3.3 V

[devices.light]                 # any name in small letters
driver = "auris-gpio-led"
bind = { output = 23 }

[devices.bell]
driver = "auris-gpio-button"
bind = { input = 32 }           # the button is between this pin and ground
active_low = true
pull = "up"

[devices.distance]
driver = "auris-vl53l0x"
bind = { bus = "i2c0" }
address = 0x29
```

`[board]` can also have `revision`, `usb_serial`, and `test_only = true`. An unknown or misspelled setting is an error, and so is a wrong `schema`.

## Drivers

| Driver | `bind` | Settings | Type in the module |
|---|---|---|---|
| `auris-gpio-button` | `input` | `active_low`, `pull`, `debounce_ms`, `long_press_ms`, `wake`, `edge_interrupt` | [`Button`](../sdk/devices.md#buttons) |
| `auris-gpio-led` | `output` | `active_low`, `in_sleep` | [`Light`](../sdk/devices.md#lights) |
| `auris-mock-indicator` | `output` | `active_low`, `in_sleep` | [`Indicator`](../sdk/devices.md#lights) |
| `auris-vl53l0x` | `bus` | `address`, required, always `0x29` | [`DistanceSensor`](../sdk/devices.md#a-distance) |
| `auris-adc-voltage` | `input` | `upper_ohms` and `lower_ohms`, `calibration` | [`VoltageInput`](../sdk/devices.md#a-voltage) |
| `auris-ds18b20` | `bus`, of the type `one-wire` | None | [`TemperatureSensor`](../sdk/devices.md#a-temperature) |
| `auris-pwm` | `output` | `frequency_hz`, required, `active_low` | [`PwmOutput`](../sdk/devices.md#pwm) |
| `auris-pulse-input` | `input` | `pull`, `longest_us` | [`PulseInput`](../sdk/devices.md#pulses) |
| `auris-i2c-device`, for any other device | `bus` | `address`, required, `0x08` to `0x77` | [`I2cDevice`](../sdk/devices.md#any-other-device-on-a-bus) |
| `auris-spi-device`, for any other device on SPI | `bus`, `cs` | `frequency_hz`, required, 100,000 to 10,000,000, and `mode` (0) | [`SpiDevice`](../sdk/devices.md#a-device-on-spi) |

- `pull` is `"up"`, `"down"` or `"none"`. Without it, there is none.
- `debounce_ms` is 50 if it is not there, and at most 1000.
- `long_press_ms` is 1000 if it is not there, and at most 60,000. With 0, there is no long press.
- With `wake = true`, a button wakes the device from [deep sleep](../sdk/sleep.md#what-wakes-it), on the pins that can do it. Without `[services.sleep]` it does nothing. In [light sleep](../sdk/light-sleep.md) every button wakes the device without it.
- `in_sleep = "keep"` leaves an output as it is [in deep sleep](../sdk/sleep.md#outputs). Without it, or with `"off"`, the output goes off. In light sleep, outputs always stay as they are.
- `edge_interrupt` is read and checked, but nothing uses it yet.
- `frequency_hz` of PWM is 10 to 40,000. `longest_us` is 10 to 98,000, and 20,000 if it is not there.
- An I2C bus needs `frequency_hz`, from 10,000 to 400,000. Without `pull_up_ohms`, the build warns.
- The other settings are `false` if they are not there.

Each driver is a package in [`drivers/`](../../../../../drivers) that knows no chip, no pin and no kernel, only the traits of `embedded-hal` 1.0 and of `auris-one-wire`. `auris-pwm`, `auris-pulse-input`, `auris-i2c-device` and `auris-spi-device` are part of the system. Every program compiles all of them, and the linker keeps those that the board file names.

**No driver has been tried with a real part yet.** [Devices](../sdk/devices.md) says what was tested.

### A driver from a package

The driver can also be in a package that the project has added. Its settings are those that the package names:

```toml
[devices.lamp]
class = "light.v1"              # optional: the kind of device that this place needs
driver = "auris-pwm-led"
bind = { output = 13 }
frequency_hz = 1000
```

| Setting | For |
|---|---|
| `class` | Any device. The build stops if the driver does not provide it |
| `address` | A part on I2C, required. The driver says which ones the part can have |
| `frequency_hz` | A PWM output, required, 10 to 40,000. All PWM outputs of the device share it |
| `active_low` | Outputs of any kind. All of the device share it |
| `pull` | Inputs. All of the device share it |
| Any other | The options of the driver |

[Kinds of devices](../drivers/device-classes.md#a-driver-from-a-package) shows how a program uses such a device.

## Buses

| `type` | Names | `bind` | Settings |
|---|---|---|---|
| `"i2c"` | `i2c0`, `i2c1` | `sda` and `scl` | `frequency_hz`, required, and `pull_up_ohms` |
| `"uart"` | `uart1`, `uart2` | `tx`, `rx` or both | `baud`, required, `parity` and `stop_bits`. See [serial lines](../drivers/serial-lines.md) |
| `"spi"` | `spi2`, `spi3` | `sck`, with `mosi`, `miso` or both | None. Each device has its own speed and mode |
| `"one-wire"` | `onewire0`, `onewire1` | `data` | `pull_up_ohms`, 1000 to 5100. Without it, the build warns |

## A voltage

A voltage above about 2.2 V needs two resistors:

```toml
[devices.battery]
driver = "auris-adc-voltage"
bind = { input = 34 }
upper_ohms = 100000             # from the voltage to the pin
lower_ohms = 100000             # from the pin to ground
calibration = "boards/calibration.toml"     # optional
```

**The pin must never get more than 3.3 V.** With two resistors of 100 kOhm, 4.2 V become 2.1 V. Put 100 nF from the pin to ground, because such large resistors charge the ADC slowly.

Resistors and ADC can both be several percent off. To correct that for one board, leave out `calibration`, apply two voltages that are far apart, and write down what the program reports and what a multimeter shows:

```toml
schema = 1

[low]
reported_mv = 3012
measured_mv = 3050

[high]
reported_mv = 4118
measured_mv = 4180
```

These numbers belong to one board, so another one needs its own file.

## Who checks

`auris build` and `board!` refuse the same files. Only `auris build` shows warnings. A program without `board!` also works, but then only `auris build` checks its board file.
