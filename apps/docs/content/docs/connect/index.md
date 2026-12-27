---
description: What Auris Connect will be, and which groundwork for Bluetooth exists.
branch: main
code: [docs/roadmap.md, docs/go-or-no-go.md, examples/esp32/bluetooth/src/main.rs, benchmarks/bluetooth-hour-iphone-227fd1c.txt]
---

# Auris Connect

Auris Connect is the part of Auris for connections to phones and other devices, at first over Bluetooth.

**Bluetooth works in an example, and not in your own programs yet.** The `auris` package has nothing for it.

## What the example has shown

The `bluetooth` example is a device named Auris. On 27 December 2026, on the ESP32:

- An iPhone paired with it, and that connection held for 3,600 seconds without a loss. The [result](../../../../../benchmarks/bluetooth-hour-iphone-227fd1c.txt) has the numbers.
- Its image takes 390.9 KiB. The heap of the radio reached 11,328 bytes, and did not grow during the hour.

It is only for this test. It stores no keys, and anyone near can pair with it at any time. One attempt to pair before the long connection failed, and why is not known.

The Bluetooth host in it is TrouBLE, which runs on Embassy's executor in a thread of the kernel.

## The groundwork

| What | Where |
|---|---|
| [The size test](size-test.md) of a Bluetooth program, and the decision to go on | `main` |
| [Factory data](factory-data.md): the address of the device and the ADC calibration | `main` |
| [Random numbers](random-numbers.md) that are refused when they would not be random | `main` |
| [The radio copy](radio-copy.md): Espressif's driver on Auris' own hardware layer | `main` |

The [roadmap](../../../../../docs/roadmap.md) lists what comes next.

## Why a copy

The part of the ESP32 that controls Bluetooth has no public source code. Espressif publishes closed libraries for it, and an open driver around them, `esp-radio`. That driver needs Espressif's hardware layer, `esp-hal`.

Auris keeps its own copy of the driver and replaces everything that `esp-hal` did. So an Auris image never holds `esp-hal`, and only the radio brings closed code.
