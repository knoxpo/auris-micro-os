---
description: What happens between the bootloader and your first thread, without any Espressif package.
branch: main
code:
  - ports/esp32/runtime/src/lib.rs
  - ports/esp32/start/src/lib.rs
  - ports/esp32/chip/src/reset.rs
  - scripts/own_code.sh
---

# Start-up

The code from the bootloader to the first thread is part of Auris. No package from Espressif is linked, only the functions in the chip's own ROM are used. `scripts/own_code.sh` checks that for the bootloader and for every example. Only programs with the [radio driver](../../../connect/radio-copy.md#what-is-left-from-espressif) may link one, for the closed Bluetooth libraries.

```steps What the runtime does before your program
# All interrupts are masked
# The processor is set up | Register windows, stack and vectors
# Variables are cleared | Those that start as zero
# Empty addresses are forbidden | The lowest 512 MiB and the upper half of the address space raise an exception
# The processor goes to 240 MHz
- [Clock](clock-and-timers.md): The bootloader leaves it at 40 MHz.
# The clock in microseconds starts
# Two stacks get a guard | The main stack and the interrupt stack
# The chip is checked | A revision below 3.0 ends in a panic
# * The start package runs | It stores the last crash record and starts the kernel
```

Null pointers raise an exception. Reading an empty address between `0x20000000` and `0x80000000` mostly does not, and gives a meaningless value.

## Exceptions

An exception prints its cause, the address and all registers, and then panics with the same message. So it also leaves a [crash record](../../../kernel/crash-records.md). An interrupt that is enabled without a handler is reported in the same way.

## Which chip, and why it started

`auris_chip_esp32::reset` answers two questions:

- `revision()` gives the revision of the chip, such as `(3, 1)`.
- `reason()` says why it started: power, software, one of the watchdogs, a supply voltage that was too low, and others.

## The packages of the port

| Package | What it does |
|---|---|
| `auris-chip-esp32` | Registers: clock, timers, interrupts, serial, pins, flash, watchdog |
| `auris-runtime-esp32` | Start-up, exceptions, and the way in and out of interrupts |
| `auris-kernel-esp32` | Connects the kernel to the chip, and keeps crash records |
| `auris-start-esp32` | Starts a program that uses the `auris` package |
| `auris-radio-esp32` | The [radio driver](../../../connect/radio-copy.md). Only for programs with Bluetooth |
| `auris-bootloader-esp32` | The [bootloader](../../../ota/slots.md) |

A program with the `auris` package names none of them. The test programs in `examples/esp32` use them directly.

## Always with optimisation

Auris does not run without optimisation, because flash access would then hang the chip. So such a build stops with a message. The projects from `auris new` are set up for that, also in the `dev` profile.
