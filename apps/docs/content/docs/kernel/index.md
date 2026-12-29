---
description: What the kernel is, what it takes care of, and how it relates to the rest of Auris.
branch: main
code: [crates/kernel/src/lib.rs, crates/kernel/src/port.rs, crates/kernel/src/sched.rs, crates/auris/src/lib.rs, docs/roadmap.md]
---

# Auris Kernel

The kernel is the base of Auris. It decides which thread runs, wakes those that wait, and keeps the time. Everything else stands on it.

It is a package of its own, `auris-kernel`, and holds the same code on every processor. Three rules shape it:

- **It never allocates memory.** Threads, stacks and [primitives](primitives.md) are statics, so a program that builds has room for them.
- **It has no periodic tick.** It sets [one alarm](time.md#no-tick) for the next thing that it has to do.
- **It knows no chip.** It reaches the hardware through a short list of functions, the [port](ports.md).

## Kernel and system

Auris Micro OS is the whole system, and the kernel is one part of it:

| Part | What it does |
|---|---|
| **Auris Kernel** | Threads, time, primitives, flash windows and the trace |
| [The `auris` package](../sdk/package.md) | The one package that a program names. It passes on the threads, the time and the primitives of the kernel |
| [Boards](../boards/index.md) and [devices](../sdk/devices.md) | What is wired to which pin, and the drivers for it |
| [Bootloader](../ota/slots.md) | Chooses the version that starts, before the kernel runs |

So a program does not name the kernel itself. Two things are only in `auris-kernel` and not in `auris`: [flash windows](flash-windows.md) and the [trace](trace.md).

## How a thread comes to run

```steps From an event to the thread that waits for it
# A thread waits | For time, a permit, a mutex, a value, flags or a notification
# Something happens | An interrupt, a call from another thread, or a deadline that passes
# * The kernel wakes the thread | It goes into the list of its priority
# The most urgent thread runs | If that is another one than before, the kernel switches
```

## The pages

- [Threads and the ready queue](threads.md): how to declare threads, and which one runs
- [Time and deadlines](time.md): how to sleep and how long to wait
- [Primitives](primitives.md): semaphores, mutexes, queues, event flags and notifications
- [Interrupts](interrupts.md): why a blocking call in a handler does not compile
- [Crash records](crash-records.md): what a failure leaves behind
- [Trace](trace.md): what the scheduler did, event by event
- [Measured speed and memory](performance.md): the numbers, with their limits
- [Ports](ports.md): what the kernel asks of a chip
- [Flash windows](flash-windows.md): why the system stands still while flash is written
- [The second core](second-core.md): one function on core 1 of the ESP32, so far only tried in the emulator

## What is not there yet

- **Threads on the second core.** The kernel runs on one core. [One function without the kernel](second-core.md) can run on the other one, and that was only tried in the emulator.
- **A second port.** The ESP32 is the only one. The kernel also builds for RISC-V, but no RISC-V chip runs it.
- **The 24-hour stress run.** The longest so far took 30 minutes and found no fault.
