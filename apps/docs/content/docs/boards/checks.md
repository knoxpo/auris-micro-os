---
description: The mistakes in the wiring that the build finds, by their code.
branch: main
code: [tools/board/src/check.rs, docs/board-files.md, targets/esp32-wroom-32.toml]
---

# Board checks

A message has the file, the line, the code and the reason:

```text
boards/device.toml:10: HW-001: output of light has to drive GPIO34, which is only an input, so use another pin, such as GPIO4
```

Mistakes in the format itself, such as an unknown setting, are refused too, but have no code. Neither has a pin that cannot do what [deep sleep](../sdk/sleep.md) needs.

## Refused

| Code | Refuses |
|---|---|
| HW-001 | An output, a bus or a pull on a pin that is only an input |
| HW-002 | A pin that belongs to the flash |
| HW-003 | A pin that is used twice, or by the serial console |
| HW-004 | Two devices with the same address on one bus |
| HW-005 | An analog input on ADC2, because the radio needs that ADC for itself. Also refused in a program without the radio |
| HW-006 | Two edge interrupts in one group of pins, which chip fault 3.14 does not allow |
| HW-007 | A binding that is missing or of the wrong kind, a pin that the module does not have, or an analog input on a pin without an ADC |
| HW-008 | A driver, bus or profile that does not fit the target, or an address that the device cannot have |
| HW-009 | Pull-up resistors that are too low or too high for the bus |
| HW-010 | More PWM outputs, PWM frequencies or pulse inputs than the chip has |

## Only a warning

| Code | Warns about |
|---|---|
| HW-101 | A pin that decides how the chip starts |
| HW-102 | An input on a pin that chip fault 3.11 disturbs, on a board that uses the ADC or with a signed shell in a release |
| HW-103 | A bus without `pull_up_ohms` |

Each check has one example that passes and one that fails, in the tests of `tools/board`.

## Pull-up resistors

An I2C bus needs a resistor from each of its two lines to 3.3 V. `pull_up_ohms` is what all resistors on one line are together. Two of 10 kOhm side by side are 5 kOhm.

| Speed of the bus | Allowed |
|---|---|
| Up to 100 kHz | 1000 to 23,500 ohm |
| Above | 1000 to 7000 ohm |

A 1-Wire bus needs one from its line to 3.3 V, with 1000 to 5100 ohm.

The limits are for a bus with 50 pF. Longer wires need lower values than the check asks for. The pull-ups inside the chip are about 45 kOhm, which is too weak.

## Pins of the ESP32-WROOM-32

| Pins | What is special |
|---|---|
| 6 to 11 | Belong to the flash |
| 1 and 3 | The serial console |
| 34, 35, 36 and 39 | Only inputs, without pulls |
| 0, 2, 5, 12 and 15 | Decide how the chip starts |
| 32 to 36 and 39 | ADC1 |
| 4, 13, 14, 25 to 27, 32 to 36 and 39 | Can wake the chip from [deep sleep](../sdk/sleep.md#what-wakes-it). 0, 2, 12 and 15 could too, but are refused until that is tested, because they decide how the chip starts |
| 4, 13, 14, 25 to 27, 32 and 33 | Can keep their level in deep sleep |
| 0 to 31, and 32 to 39 | In each of these two groups, only one pin can use edge interrupts |

## Not checked yet

- Whether a driver really uses an edge interrupt. HW-006 believes the setting `edge_interrupt`.
- Whether the resistors are really there, and how long the wires are.
- Whether the two resistors of a voltage keep the pin below 3.3 V, and whether a calibration belongs to this board.

## Check without a build

`auris board check` checks the settings and the board file of the project, without a compiler and without a board. With a file, as in `auris board check boards/device.toml`, it checks only that one. `auris explain HW-001` explains a code.

`auris board init <name>` writes a new `boards/<name>.toml` with examples to change. `--target <ID>` names the chip or module, and `--board <ID>` starts with the wiring of a known board.

`auris inspect pins` shows every pin of the module and what the board file connects to it.
