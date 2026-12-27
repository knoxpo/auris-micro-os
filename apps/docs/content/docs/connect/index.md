---
description: What Auris Connect will be, what already works over Bluetooth, and what does not.
branch: main
code: [docs/roadmap.md, docs/go-or-no-go.md, examples/esp32/bluetooth/src/main.rs, crates/auris/src/lib.rs]
---

# Auris Connect

Auris Connect is the part of Auris for connections to phones and other devices, at first over Bluetooth LE.

**An iPhone has paired with an example on the ESP32, and stayed connected for an hour.** That is the groundwork. There is no Bluetooth in the `auris` package yet, so a project from `auris new` cannot use it in a supported way.

## What works

| What | State |
|---|---|
| [The `bluetooth` example](first-connection.md) | A phone can see it, connect, pair, and get a number every second |
| [The Bluetooth host](host.md) | TrouBLE, connected to the radio driver by `auris-bluetooth` |
| [The radio driver](radio-copy.md) | Starts the controller on the kernel and the hardware layer of Auris |
| [Async tasks](../kernel/async-tasks.md) | Run the host inside a kernel thread |
| [Factory data](factory-data.md) and [random numbers](random-numbers.md) | The address of the device, and numbers for keys |

[What was measured](measured.md) has the size, the memory and the times.

## What does not exist yet

- **An interface for your program.** The example names the packages below `auris` itself, and those can change.
- **Stored keys.** A phone pairs again on each connection.
- **A decision about who may pair,** and what a paired phone may do.
- **Reconnecting,** and a protocol for devices.
- **Updates over Bluetooth.**
- **Classic Bluetooth, Wi-Fi and other radios.**

The [roadmap](../../../../../docs/roadmap.md) has these in the phases M6, M7 and M9.

## Why a copy of the driver

The part of the ESP32 that controls Bluetooth has no public source code. Espressif publishes closed libraries for it, and an open driver around them, `esp-radio`. That driver needs Espressif's hardware layer, `esp-hal`.

Auris keeps its own copy of the driver and replaces everything that `esp-hal` did. So an Auris image never holds `esp-hal`, and only the radio brings closed code.
