---
description: The Bluetooth driver of the ESP32 on the kernel of Auris, what it takes, and what is still closed code.
branch: main
code:
  - ports/esp32/radio/ORIGIN.md
  - ports/esp32/radio/CALLBACKS.md
  - ports/esp32/radio/src/lib.rs
  - ports/esp32/radio/src/calibration.rs
  - scripts/own_code.sh
  - benchmarks/radio-start-374ca4e9c3f8.txt
---

# The radio driver

`auris-radio-esp32`, in `ports/esp32/radio`, started as a copy of two packages of the esp-hal project, `esp-radio` 1.0.0-rc.0 and `esp-phy` 0.4.0. It is now changed heavily, and runs on the hardware layer and the kernel of Auris. It does Bluetooth LE only.

```layers The radio driver and what it stands on
# Controller | From Espressif, closed
- libbtdm_app: The Bluetooth controller. There is no source code for it.
- libphy: Starts and calibrates the analog part of the radio.
- librtc: A few functions that the other two call.
- libprintf: sprintf for the controller.
# * auris radio driver | The changed copy
- Callbacks: The functions that the closed libraries call, for memory, queues, semaphores and threads.
- Packets: The way to and from the controller.
- Calibration: Keeps what the radio measured. This part is new.
# Kernel and ESP32 port | Written for Auris, except the radio's power and clocks
- [Threads and primitives](../kernel/primitives.md): In place of Espressif's scheduler.
- [Interrupts](../boards/espressif/esp32-devkit-v1/interrupts.md): The libraries use lines that are kept for them.
- [Random numbers](random-numbers.md): For the libraries too.
```

## Start it

```rust
// SAFETY: nothing else in this program uses flash commands.
let mut flash = WindowedFlash::new(&cx, unsafe { RomFlash::new() });
let (radio, calibration) = match Radio::start(&cx, &mut flash) {
    Ok(started) => started,
    Err(error) => panic!("the radio did not start: {error:?}"),
};
```

The package brings its own linker script, so a program needs nothing more in its build script. A [host](host.md) takes `radio` from here.

The radio has to be calibrated. The first start measures and stores the result at `0x012000` in flash, and later starts reuse it. Now and then the library refuses good stored data. Then the start measures again and stores the new result. The record has a checksum, and belongs to one chip and one version of the library. [`auris flash`](../cli/flash.md#what-it-writes) keeps it, and `scripts/run.sh` erases it.

## What it takes

From the start until the next reset:

| What | How much |
|---|---|
| Memory of the controller | The 64 KiB below `3FFC0000` |
| Heap | 48 KiB of the upper data RAM |
| A thread | Of priority 29. The priorities from 28 up are meant for the radio |
| Interrupts | The lines 5, 7 and 8, at level 1. They wait [while flash is written](../kernel/flash-windows.md) |
| ADC | Both while it starts, and ADC2 for good |
| Clock of the processor | It has to stay as it is. `clock::set` panics |

**It cannot be switched off,** and the controller never sleeps. Its need for power has not been measured.

## What is left from Espressif

One package, `esp-wifi-sys-esp32` 0.4.0. It brings the closed libraries and the types of their functions, and has no dependencies. `scripts/own_code.sh` and `auris build` refuse every other Espressif package. They refuse this one too, if anything but the radio driver uses it.

The closed libraries take 120 KiB of a program. They come without source code, so we cannot check what they do.

Some more of the code comes from Espressif as source: the radio's power and clocks in the chip package, and a list of 279 addresses in the ROM, from `esp-rom-sys` 0.1.6.

## What was tested

- **The start.** `radio-start` starts the controller, sends it 10 commands, advertises and listens. It passes on the ESP32, with new and with stored calibration.
- **The callbacks.** The closed library can call 61 functions of the driver. `callback-test` checks 55 of them on the ESP32, and `radio-start` one more. The other 5 do not exist in Auris, and a call would panic with the name. The library has never called them. The [list](../../../../../ports/esp32/radio/CALLBACKS.md) has all 61.
- **Connections.** [An iPhone and a Mac](measured.md), for an hour each.

```bash
scripts/run.sh radio-start 60 "radio-start: ok"
scripts/run.sh callback-test 30 "callback-test: ok"
```

## Licences

The two packages state `MIT OR Apache-2.0`, and the copy keeps that licence. Before a product or a release goes out, a person has to decide some open questions. For example, the closed libraries come without a licence text. The [list](../../../../../ports/esp32/radio/ORIGIN.md#not-clear-about-the-licences) names all of them.
