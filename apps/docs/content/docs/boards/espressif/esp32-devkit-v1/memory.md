---
description: What is where in the flash and the memory of the ESP32.
branch: main
code:
  - docs/esp32-memory.md
  - ports/esp32/runtime/auris-memory.x
  - ports/esp32/chip/src/layout.rs
  - tools/pack/src/lib.rs
---

# Memory map

::demo esp32-memory Choose a region to see its addresses, its size and its use. The rows are not to scale.

## Flash

This is the map of the profile `micro`. [Lite](../../profiles.md#lite) and [Nano](../../profiles.md#nano) have their own.

| From | To | Use |
|---|---|---|
| `0x000000` | `0x001000` | Reserved |
| `0x001000` | `0x00E000` | Bootloader, at most 48 KiB, and later its signature |
| `0x00E000` | `0x010000` | Reserved. Auris does not use a partition table |
| `0x010000` | `0x012000` | Slot choice, two sectors |
| `0x012000` | `0x013000` | Set aside for radio calibration |
| `0x013000` | `0x017000` | Set aside for factory data |
| `0x017000` | `0x019000` | The progress of an update |
| `0x019000` | `0x020000` | Reserved. Tests use the first 4 KiB |
| `0x020000` | `0x100000` | Slot A |
| `0x100000` | `0x1E0000` | Slot B |
| `0x1E0000` | `0x1F0000` | Settings and pairing keys |
| `0x1F0000` | `0x200000` | Crash records, and later logs |
| `0x200000` | `0x400000` | For [storage volumes](../../../../../../../docs/storage-format.md), behind the 2 MiB of Micro. Only `volume-test` uses it yet |

A slot has 896 KiB. The build allows a program 704 KiB. The last sector of a slot holds the [image record](../../../ota/image-format.md).

## Memory for programs

| Region | Addresses | Size | Use |
|---|---|---|---|
| Main data RAM | `3FFC0000` to `3FFE0000` | 128 KiB | Variables and stacks |
| Upper data RAM | `3FFE7E30` to `40000000` | 98,768 bytes | Large buffers |
| Instruction RAM | `40080400` to `400A0000` | 127 KiB | Code that must run while flash is written |
| RTC memory | `50000000` to `50002000` | 8 KiB | Survives a reset. Crash records use the first 716 bytes |

The 64 KiB from `3FFB0000` are kept free for the Bluetooth controller. A program without Bluetooth could have them, but the map does not give them out for now. A program with the [radio driver](../../../connect/radio-copy.md#what-it-takes) also gives it 48 KiB of the upper data RAM.

The three large regions and the Bluetooth region were tested on the ESP32: every free word was written, read back, and tested again with every bit reversed. [The notes](../../../../../../../docs/esp32-memory.md) have the details, and list what was not tested.
