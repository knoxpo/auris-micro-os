# How it works

## From power-on to your program

The start of a program on the ESP32:

1. **The chip's ROM**: Loads the Auris bootloader from 0x1000 in flash
2. **The bootloader**: Starts a watchdog of 9 seconds and chooses a slot
   - [Slots](/auris-micro-os/docs/ota/slots.md): It checks the SHA-256 of the whole image before it starts it.
   - [Trial](/auris-micro-os/docs/ota/trial.md): A new version gets one start to show that it works.
3. **The runtime**: Sets up the processor
   - [Start-up](/auris-micro-os/docs/boards/espressif/esp32-devkit-v1/start-up.md): Stack, vectors, 240 MHz, and the clock in microseconds.
4. **The start package**: Prepares the system
   - [Crash records](/auris-micro-os/docs/kernel/crash-records.md): If the last run crashed, its record is printed and moved to flash.
5. **The kernel**: Starts all threads that app! names
   - [Threads](/auris-micro-os/docs/kernel/threads.md): The most urgent one runs first.
6. **Five seconds later**: The program confirms itself
   - [Trial](/auris-micro-os/docs/ota/trial.md): If this was a trial, this version is now the one to go back to.

## How the parts fit together

Which package uses which. Choose one to see why:

- **Your program**: Threads, and one dependency
   - uses auris: The threads and primitives, app! and println!
- **auris**: The package for programs
   - uses auris-start-esp32: Starts the program on the chip
   - uses auris-kernel: Passes on its threads and primitives
- **auris-start-esp32**: Starts a program that uses auris
   - uses auris-kernel-esp32: Collects the last crash record, and writes flash while threads run
   - uses auris-kernel: Starts the threads
   - uses auris-boot: Confirms a new version
- **auris-kernel**: The same on every processor
- **auris-kernel-esp32**: Connects the kernel to the chip
   - uses auris-kernel: Defines the functions that the kernel asks for
   - uses auris-runtime-esp32: Interrupts, and the switch from thread to thread
   - uses auris-crash: What a crash record is, and how flash keeps it
- **auris-runtime-esp32**: Start-up, exceptions and interrupts
   - uses auris-chip-esp32: Clock, timer, watchdog and serial output
- **auris-chip-esp32**: The registers of the ESP32
   - uses auris-boot: What a layout of slots is
- **auris-crash**: Crash records
   - uses auris-boot: Access to flash, and the checksum
- **auris-boot**: Which slot to start
- **Bootloader**: auris-bootloader-esp32, a program of its own
   - uses auris-boot: Chooses the slot
   - uses auris-chip-esp32: Flash, watchdog and serial output

The packages of the port use some of the lower ones directly too. The map leaves those lines out.

## Ideas behind it

**Everything is known at build time.** Threads, stacks and primitives are statics, and the kernel never allocates. So a program that builds has room for all of them.

**The type system knows where code runs.** Each call that may block asks for a `ThreadCx`, which only threads have. An interrupt handler gets an `IsrCx` instead. So [a blocking call in an interrupt does not compile](/auris-micro-os/docs/kernel/interrupts.md).

**No tick.** The kernel sets one alarm for the next thing that it has to do. When there is nothing to do, the processor waits for an interrupt.

**The kernel does not know the chip.** It needs a short list of functions from a [port](#ports), such as reading the clock and switching the stack.

**A failure leaves a trace.** A panic or an overrun stack ends in a reset and a [record](/auris-micro-os/docs/kernel/crash-records.md) of what happened. So does a hang of the whole system in the first five seconds. After that, no watchdog runs yet.

## Ports

A port defines the functions that [`crates/kernel/src/port.rs`](https://github.com/knoxpo/auris-micro-os/blob/main/crates/kernel/src/port.rs) lists. In return, it calls `on_switch` when it switches threads and `on_alarm` from its timer interrupt.

The ESP32 is the only port. The kernel, the boot logic and the crash records also build for RISC-V without a change, and `scripts/check.sh` tests that they do. No RISC-V chip runs them yet.
