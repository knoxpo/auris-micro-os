---
description: What Auris Micro OS is, what it has today, and where to start.
branch: main
code: [README.md, crates/kernel/src/lib.rs, crates/auris/src/lib.rs, crates/boot/src/lib.rs]
---

# Overview

Auris Micro OS is a small real-time operating system in Rust. It has its own kernel and its own bootloader. The first supported chip is the ESP32, revision 3.0 or newer.

There is no release yet. Projects work with a local copy of [the repository](https://github.com/knoxpo/auris-micro-os), on Apple silicon Macs.

## What it has today

- **A kernel** with preemptive [threads](kernel/threads.md) of fixed priority. It never allocates memory and has no periodic tick.
- **[Primitives](kernel/primitives.md)** for threads and interrupts to work together: semaphores, mutexes with priority inheritance, queues, event flags and notifications.
- **A bootloader** with two slots. A new version gets [one trial](ota/trial.md), and the last good one comes back if it fails.
- **[Crash records](kernel/crash-records.md)** that survive a reset and say which thread failed, and why.
- **One package for programs**, [`auris`](sdk/package.md), and the [`auris` command](cli/index.md), which creates, builds and flashes a project.

No Auris program links a package from Espressif. A script checks that for the bootloader and for every example.

```layers From your program down to the chip
# Your program | Threads and the app! macro
- auris: The one package that a program needs. It passes on the threads and primitives of the kernel, and has app! and println!.
# * Kernel | The same on every processor
- [auris-kernel](kernel/threads.md): Threads, time and primitives. It reaches the chip only through one list of functions.
- [auris-crash](kernel/crash-records.md): What a crash leaves behind, and how it is kept in flash.
- [auris-boot](ota/trial.md): Which of the two slots to start. The bootloader uses it, and the running program confirms itself with it.
# ESP32 port | Everything that knows the chip
- [Start-up](esp32/start-up.md): From the bootloader to the first line of the program.
- [Clock and timers](esp32/clock-and-timers.md): 240 MHz, and a clock in microseconds.
- [Interrupts](esp32/interrupts.md): Handlers of level 1 to 3, and the way to switch threads.
- [Serial and pins](esp32/serial-and-pins.md): Output, input and plain pins.
- [Watchdog](esp32/watchdog.md): Resets the chip when a new version hangs during its trial.
# ESP32 | Revision 3.0 or newer
```

## Where to start

1. [Install](installation.md) the pinned tools.
2. Follow the [quick start](quick-start.md) to a program that runs on a board.
3. Read [how it works](how-it-works.md) for the way from power-on to your first thread.

[Where the project stands](status.md) lists what is finished and what is not.
