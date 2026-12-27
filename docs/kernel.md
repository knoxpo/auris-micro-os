# Auris Kernel

The kernel is the base of Auris. It decides which thread runs, wakes those that wait, and keeps the time. Everything else stands on it.

It is a package of its own, `auris-kernel`, and holds the same code on every processor. Three rules shape it:

- **It never allocates memory.** Threads, stacks and [primitives](/docs/kernel/primitives.md) are statics, so a program that builds has room for them.
- **It has no periodic tick.** It sets [one alarm](/docs/kernel/time.md#no-tick) for the next thing that it has to do.
- **It knows no chip.** It reaches the hardware through a short list of functions, the [port](/docs/kernel/ports.md).

## Kernel and system

Auris Micro OS is the whole system, and the kernel is one part of it:

| Part | What it does |
|---|---|
| **Auris Kernel** | Threads, time, primitives, flash windows and the trace |
| [The `auris` package](/docs/sdk/package.md) | The one package that a program names. It passes on the threads, the time and the primitives of the kernel |
| [Boards](/docs/boards.md) and [devices](/docs/sdk/devices.md) | What is wired to which pin, and the drivers for it |
| [Bootloader](/docs/ota/slots.md) | Chooses the version that starts, before the kernel runs |

So a program does not name the kernel itself. Two things are only in `auris-kernel` and not in `auris`: [flash windows](/docs/kernel/flash-windows.md) and the [trace](/docs/kernel/trace.md).

## How a thread comes to run

From an event to the thread that waits for it:

1. **A thread waits**: For time, a permit, a mutex, a value, flags or a notification
2. **Something happens**: An interrupt, a call from another thread, or a deadline that passes
3. **The kernel wakes the thread**: It goes into the list of its priority
4. **The most urgent thread runs**: If that is another one than before, the kernel switches

## The pages

- [Threads and the ready queue](/docs/kernel/threads.md): how to declare threads, and which one runs
- [Time and deadlines](/docs/kernel/time.md): how to sleep and how long to wait
- [Primitives](/docs/kernel/primitives.md): semaphores, mutexes, queues, event flags and notifications
- [Interrupts](/docs/kernel/interrupts.md): why a blocking call in a handler does not compile
- [Crash records](/docs/kernel/crash-records.md): what a failure leaves behind
- [Trace](/docs/kernel/trace.md): what the scheduler did, event by event
- [Measured speed and memory](/docs/kernel/performance.md): the numbers, with their limits
- [Ports](/docs/kernel/ports.md): what the kernel asks of a chip
- [Flash windows](/docs/kernel/flash-windows.md): why the system stands still while flash is written

## What is not there yet

- **The second core.** The kernel runs on one core.
- **A second port.** The ESP32 is the only one. The kernel also builds for RISC-V, but no RISC-V chip runs it.
- **The 24-hour stress run.** The longest so far took 30 minutes and found no fault.
