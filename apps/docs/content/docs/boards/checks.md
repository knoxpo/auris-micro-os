---
description: The mistakes in the wiring that the build finds, by their code.
branch: phase/3-boards-and-sdk
code: [tools/board/src/check.rs, docs/board-files.md, targets/esp32-wroom-32.toml]
---

# Board checks

A message has the file, the line, the code and the reason:

```text
boards/device.toml:10: HW-001: output of light has to drive GPIO34, which is only an input, so use another pin, such as GPIO4
```

Mistakes in the format itself, such as an unknown setting, are refused too, but have no code.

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
| HW-008 | A driver, bus or profile that does not fit the target |

## Only a warning

| Code | Warns about |
|---|---|
| HW-101 | A pin that decides how the chip starts |
| HW-102 | An input on a pin that chip fault 3.11 disturbs, on a board that uses the ADC |

Each check has one example that passes and one that fails, in the tests of `tools/board`.

## Pins of the ESP32-WROOM-32

| Pins | What is special |
|---|---|
| 6 to 11 | Belong to the flash |
| 1 and 3 | The serial console |
| 34, 35, 36 and 39 | Only inputs, without pulls |
| 0, 2, 5, 12 and 15 | Decide how the chip starts |
| 32 to 36 and 39 | ADC1 |
| 0 to 31, and 32 to 39 | In each of these two groups, only one pin can use edge interrupts |

## Not checked yet

- Whether a driver really uses an edge interrupt. HW-006 believes the setting `edge_interrupt`.
- Whether `wake` works on the pin.
- The calibration of a voltage, which has no setting yet.
