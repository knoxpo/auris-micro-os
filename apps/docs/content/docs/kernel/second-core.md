---
description: How a program runs one function on the second core of the ESP32, what it may do there, and what is not tested yet.
branch: phase/6-connect
code: [ports/esp32/kernel/src/second_core.rs, ports/esp32/chip/src/second_core.rs, ports/esp32/runtime/src/second_core.rs, examples/esp32/second-core-test/src/main.rs, proposals/second-core.md]
---

# The second core

The ESP32 has two cores. The kernel, the drivers and all threads run on core 0. Core 1 can run **one function of your program** beside them, for example a calculation that takes long.

**This is the first of three steps, and it only ran in Espressif's emulator.** It has not run on a board yet. Do not use it in a product before the [tests on the board](../../../../../proposals/second-core.md#tests) are done. Threads on core 1 are the second step, and are only planned.

It is in the package `auris-kernel-esp32`, with the feature `second-core`. The `auris` package does not have it yet.

## Start it

```rust
use core::sync::atomic::{AtomicU32, Ordering::Relaxed};

use auris_kernel_esp32::second_core::{self, SecondCoreCx, SecondCoreStack};

static STACK: SecondCoreStack<4096> = SecondCoreStack::new();
static ROUNDS: AtomicU32 = AtomicU32::new(0);

fn work(cx: SecondCoreCx) -> ! {
    loop {
        // Runs on core 1, from flash.
        ROUNDS.fetch_add(1, Relaxed);
    }
}

// In a thread:
second_core::start(&cx, &STACK, work);
```

The function never returns, and starts once. Only a crash or a restart ends it.

## What it may do

Core 1 calculates, reads constants and the clock, and shares data through atomics. It has no kernel and no driver. The compiler refuses:

| Mistake | Why it does not compile |
|---|---|
| The function of a thread, or a closure that takes the context of a thread along | `start` takes a plain function with a `SecondCoreCx` |
| Waiting for a lock, a queue or a time, or sending something | These calls want a `ThreadCx`, and core 1 has none |
| A function that ends | Core 1 would have nothing to go on with |
| The stack of a thread | It has another type |
| A shared `Cell` | A static has to be `Sync`, as everywhere in Rust |

**A few calls the compiler cannot see**, because they ask for no context: `Semaphore::try_acquire`, waking an async task, or setting up a pin. On core 1, they end in a panic that says so. `println!` works there, but its lines can mix with those of core 0.

## Flash, crashes and restarts

- **While flash is written, core 1 stands still**, like the threads. An erase took up to 24 ms on the board. If core 1 does not stop within 10 ms, the program ends in a panic. Only code that masks all interrupts can cause that.
- **A panic or a fault on either core stops both.** It leaves one [crash record](crash-records.md). If core 1 failed, the name of the thread is `core 1`, and the message ends with the thread that core 0 was running, if there is room.
- **A restart stops core 1 first**, and it can start again afterwards.
- **Its stack is watched**, and `stack_use` says how much of it was used.
- **Nothing notices if core 1 hangs**, except the next flash write. The [supervisor](../sdk/supervisor.md) does not watch it yet.

## What it costs

A program without the feature stays the same to the byte. With it, each critical section also asks which core it is on. `kernel-test` got 2,088 bytes of instruction RAM and 1,056 bytes of other code larger by that, without starting core 1. The time was not measured, because the emulator does not show it. The cache of core 1 takes 32 KiB that no program can use anyway.

## Not solved yet

The chip has a [fault, number 3.15](../../../../../proposals/second-core.md#fault-315-in-detail), by which both cores can lock up while both use their caches. It concerns the revisions 3.0 and 3.1. A repair is planned and **not built**. The emulator has no such fault.

## The names

::api-inside ports/esp32/kernel/src/second_core.rs start

::api-inside ports/esp32/kernel/src/second_core.rs SecondCoreCx

::api-inside ports/esp32/kernel/src/second_core.rs SecondCoreStack

::api-inside ports/esp32/kernel/src/second_core.rs stack_use
