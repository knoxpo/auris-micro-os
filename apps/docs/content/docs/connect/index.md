---
description: What Auris Connect will be, what already works over Bluetooth, and what does not.
branch: phase/6-connect
code: [docs/roadmap.md, docs/go-or-no-go.md, examples/esp32/bluetooth/src/main.rs, crates/auris/src/bluetooth.rs, crates/connect/src/lib.rs]
---

# Auris Connect

Auris Connect is the part of Auris for connections to phones and other devices, at first over Bluetooth LE.

**An iPhone has paired with an example on the ESP32, and stayed connected for an hour.** That is the groundwork. Your own program can use it with the feature `bluetooth` of the `auris` package, and an iPhone [has paired with an example of that](https://github.com/knoxpo/auris-micro-os/blob/main/benchmarks/bluetooth-iphone-7647d94.txt) too. The hour was not repeated with it.

## What works

| What | State |
|---|---|
| [Bluetooth in your program](device.md) | Services, values and connections. Tested without a radio |
| [Pairing with the code on the label](pairing.md) | An owner, users and sealed messages. Tested without a radio and with simulated phones, and not reviewed by an outside expert |
| [The `bluetooth` example](first-connection.md) | A phone can see it, connect, pair, and get a number every second |
| [The Bluetooth host](host.md) | TrouBLE, connected to the radio driver by `auris-bluetooth` |
| [The radio driver](radio-copy.md) | Starts the controller on the kernel and the hardware layer of Auris |
| [Async tasks](../kernel/async-tasks.md) | Run the host inside a kernel thread |
| [Factory data](factory-data.md) and [random numbers](random-numbers.md) | The address of the device, and numbers for keys |

[What was measured](measured.md) has the size, the memory and the times.

## What does not exist yet

- **Stored keys on real devices.** A program can [keep them](device.md#let-a-phone-come-back). That was tested with simulated phones: on a computer and, without the radio and without a restart, [on the ESP32](../../../../../benchmarks/connect-test-esp32.txt). Not with a real phone.
- **An app.** The device side of [pairing](pairing.md) and of the [messages](../../../../../docs/connect-messages.md) is there, but only simulated phones know the other side.
- **Pairing on real devices.** It ran on an ESP32 only with a simulated phone and without the radio, and nobody has printed a label.
- **The outside review of pairing and sealing.** Do not rely on them before.
- **Updates over Bluetooth.**
- **Classic Bluetooth, Wi-Fi and other radios.**

The [roadmap](../../../../../docs/roadmap.md) has these in the phases M6, M7 and M9.

## Why a copy of the driver

The part of the ESP32 that controls Bluetooth has no public source code. Espressif publishes closed libraries for it, and an open driver around them, `esp-radio`. That driver needs Espressif's hardware layer, `esp-hal`.

Auris keeps its own copy of the driver and replaces everything that `esp-hal` did. So an Auris image never holds `esp-hal`, and only the radio brings closed code.
