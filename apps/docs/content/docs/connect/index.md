---
description: What Auris Connect will be, and which groundwork for Bluetooth exists.
branch: main
code: [docs/roadmap.md, docs/go-or-no-go.md]
---

# Auris Connect

Auris Connect is the part of Auris for connections to phones and other devices, at first over Bluetooth.

**No connection works yet.** A program cannot use the radio, and the `auris` package has nothing for it. These pages describe the groundwork that is finished:

| What | Where |
|---|---|
| [The size test](size-test.md) of a Bluetooth program, and the decision to go on | `main` |
| [Factory data](factory-data.md): the address of the device and the ADC calibration | `phase/2-radio-contract` |
| [Random numbers](random-numbers.md) that are refused when they would not be random | `phase/2-radio-contract` |
| [The radio copy](radio-copy.md): Espressif's driver on Auris' own hardware layer | `phase/2-radio-contract` |

The [roadmap](../../../../../docs/roadmap.md) lists what comes next.

## Why a copy

The part of the ESP32 that controls Bluetooth has no public source code. Espressif publishes closed libraries for it, and an open driver around them, `esp-radio`. That driver needs Espressif's hardware layer, `esp-hal`.

Auris keeps its own copy of the driver and replaces everything that `esp-hal` did. So an Auris image never holds `esp-hal`, and only the radio brings closed code.
