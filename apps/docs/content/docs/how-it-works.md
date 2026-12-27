---
description: The way from power-on to your threads, and the ideas that the system is built on.
branch: main
code:
  - ports/esp32/bootloader/src/main.rs
  - ports/esp32/runtime/src/lib.rs
  - ports/esp32/start/src/lib.rs
  - crates/kernel/src/port.rs
---

# How it works

## From power-on to your program

```steps The start of a program on the ESP32
# The chip's ROM | Loads the Auris bootloader from 0x1000 in flash
# The bootloader | Starts a watchdog of 9 seconds and chooses a slot
- [Slots](ota/slots.md): It checks the SHA-256 of the whole image before it starts it.
- [Trial](ota/trial.md): A new version gets one start to show that it works.
# The runtime | Sets up the processor
- [Start-up](boards/espressif/esp32-devkit-v1/start-up.md): Stack, vectors, 240 MHz, and the clock in microseconds.
# The start package | Prepares the system
- [Crash records](kernel/crash-records.md): If the last run crashed, its record is printed and moved to flash.
# * The kernel | Starts all threads that app! names
- [Threads](kernel/threads.md): The most urgent one runs first.
# Five seconds later | The program confirms itself
- [Trial](ota/trial.md): If this was a trial, this version is now the one to go back to.
```

## How the parts fit together

```map Which package uses which. Choose one to see why
# * Your program @ 0,0 | Threads, and one dependency
- auris: The threads and primitives, app! and println!
# auris @ 1,0 | The package for programs
- auris-start-esp32: Starts the program on the chip
- auris-kernel: Passes on its threads and primitives
# auris-start-esp32 @ 1,1 | Starts a program that uses auris
- auris-kernel-esp32: Collects the last crash record, and writes flash while threads run
- auris-kernel: Starts the threads
- auris-boot: Confirms a new version
# auris-kernel @ 2,1 | The same on every processor
# auris-kernel-esp32 @ 1,2 | Connects the kernel to the chip
- auris-kernel: Defines the functions that the kernel asks for
- auris-runtime-esp32: Interrupts, and the switch from thread to thread
- auris-crash: What a crash record is, and how flash keeps it
# auris-runtime-esp32 @ 1,3 | Start-up, exceptions and interrupts
- auris-chip-esp32: Clock, timer, watchdog and serial output
# auris-chip-esp32 @ 0,3 | The registers of the ESP32
- auris-boot: What a layout of slots is
# auris-crash @ 2,2 | Crash records
- auris-boot: Access to flash, and the checksum
# auris-boot @ 2,3 | Which slot to start
# Bootloader @ 0,2 | auris-bootloader-esp32, a program of its own
- auris-boot: Chooses the slot
- auris-chip-esp32: Flash, watchdog and serial output
```

The packages of the port use some of the lower ones directly too. The map leaves those lines out. It also leaves out the packages for Bluetooth, which have [a map of their own](connect/first-connection.md#how-it-is-put-together).

## Ideas behind it

**Everything is known at build time.** Threads, stacks and primitives are statics, and the kernel never allocates. So a program that builds has room for all of them.

**The type system knows where code runs.** Each call that may block asks for a `ThreadCx`, which only threads have. An interrupt handler gets an `IsrCx` instead. So [a blocking call in an interrupt does not compile](kernel/interrupts.md).

**No tick.** The kernel sets one alarm for the next thing that it has to do. When there is nothing to do, the processor waits for an interrupt.

**The kernel does not know the chip.** It needs a short list of functions from a [port](#ports), such as reading the clock and switching the stack.

**A failure leaves a trace.** A panic or an overrun stack ends in a reset and a [record](kernel/crash-records.md) of what happened. So does a hang of the whole system in the first five seconds. After that, no watchdog runs yet.

## Ports

A port defines the functions that [`crates/kernel/src/port.rs`](../../../../crates/kernel/src/port.rs) lists. In return, it calls `on_switch` when it switches threads and `on_alarm` from its timer interrupt.

The ESP32 is the only port. The kernel, async tasks, the Bluetooth package, the boot logic and the crash records also build for RISC-V without a change, and `scripts/check.sh` tests that they do. No RISC-V chip runs them yet.
