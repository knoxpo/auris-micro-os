---
description: How a program runs one function on the second core of the ESP32, what it may do there, and what the tests on a board showed.
branch: phase/6-connect
code: [ports/esp32/kernel/src/second_core.rs, ports/esp32/chip/src/second_core.rs, ports/esp32/runtime/src/second_core.rs, examples/esp32/second-core-test/src/main.rs, examples/esp32/second-core-bench/src/main.rs, benchmarks/second-core-esp32.txt, proposals/second-core.md]
---

# The second core

The ESP32 has two cores. The kernel, the drivers and all threads run on core 0. Core 1 can run **one function of your program** beside them, for example a calculation that takes long.

**This is the first of three steps.** Its [tests](../../../../../proposals/second-core.md#tests) passed on one board, with chip revision 3.1. Do not use it in a product yet: the supervisor does not watch core 1, and nobody has compared the registers with the reference manual. Threads on core 1 are the second step, and are only planned.

It is in the package `auris-kernel-esp32`, with the feature `second-core`. The `auris` package does not have it yet, so a project names that package itself, in its `Cargo.toml`. It has to come from the same place as `auris`:

```toml
[dependencies]
# With a copy of Auris on your computer, from `auris new --os-path`:
auris-kernel-esp32 = { path = "../auris-micro-os/ports/esp32/kernel", features = ["second-core"] }
# With a release, the same `git` and `tag` as in the line of `auris`:
# auris-kernel-esp32 = { git = "...", tag = "...", features = ["second-core"] }
```

No release has this feature yet.

## Start it

```rust
use core::sync::atomic::{AtomicU32, Ordering::Relaxed};

use auris_kernel_esp32::second_core::{self, SecondCoreCx, SecondCoreStack};

static STACK: SecondCoreStack<4096> = SecondCoreStack::new();
static ROUNDS: AtomicU32 = AtomicU32::new(0);

fn work(_cx: SecondCoreCx) -> ! {
    loop {
        // Runs on core 1, from flash.
        ROUNDS.fetch_add(1, Relaxed);
    }
}

// In a thread:
second_core::start(&cx, &STACK, work);
```

The function never returns, and starts once. Only a crash or a restart ends it. Its stack has at least 2,048 bytes, and a multiple of 64. Any other size does not compile. `SecondCoreCx` gives the time, with `now`.

## What it may do

Core 1 calculates, reads constants and the clock, and shares data through atomics. It has no kernel and no driver. The compiler refuses:

| Mistake | Why it does not compile |
|---|---|
| The function of a thread, or a closure that takes the context of a thread along | `start` takes a plain function with a `SecondCoreCx` |
| Waiting for a lock, a queue or a time, or sending something | These calls want a `ThreadCx`, and core 1 has none |
| A function that ends | Core 1 would have nothing to go on with |
| The stack of a thread | It has another type |
| A shared `Cell` | A static has to be `Sync`, as everywhere in Rust |

**Some calls the compiler cannot see**, because they ask for no context:

| Call on core 1 | What happens |
|---|---|
| Anything of the kernel, such as `Semaphore::try_acquire` or waking an async task | A panic |
| Setting up a pin, a driver or an interrupt, serial input, random numbers, the slot that runs, and the watchdog | A panic |
| Setting or reading a pin that core 0 has set up, and `random::weak_word` | Works |
| `println!` | Works, but its lines can mix with those of core 0 |

The panic says `core 1 cannot use the kernel, a driver or flash`. Its file and line are inside Auris, not in your program: `random.rs` for a random number, for example, and `lib.rs` for the kernel. So it names the kind of call, and you have to look for it in your function.

**Core 1 needs one interrupt for itself:** `Source::SOFTWARE[1]` of the chip package. A program that has connected it cannot start core 1, and once core 1 runs, using it ends in a panic.

## Flash, crashes and restarts

- **While flash is written, core 1 stands still**, like the threads. An erase took up to 24 ms on the board. Each use of flash also takes about 7 µs longer, to stop core 1 and let it go on. If core 1 does not stop within 10 ms, the program ends in a panic. Only code that masks all interrupts can cause that. If a flash window is opened inside another one, core 1 waits for the end of the outer one.
- **A panic or a fault on either core stops both.** It leaves one [crash record](crash-records.md). If core 1 failed, the name of the thread is `core 1`, and the message ends with the thread that core 0 was running. A long message has no room for that and leaves it out. After a bad read or write, that is usual.
- **A restart stops core 1 first**, and it can start again afterwards.
- **Once core 1 runs, the device does not sleep.** The function there has no way to say that it is done. A [light](../sdk/light-sleep.md) or [deep sleep](../sdk/sleep.md) is refused with the name `core 1`, and the idle time does not sleep. This has not been tried on a board. The [processor time](../cli/tasks.md) of threads is that of core 0 only.
- **Its stack is watched**, and `stack_use` says how much of it was used.
- **Nothing notices if core 1 hangs in a loop**, also no flash write: core 1 still stops for it. A flash write only notices a core 1 that has masked all interrupts. The [supervisor](../sdk/supervisor.md) does not watch core 1 yet.

Until it does, let core 1 count, as `ROUNDS` does above, and look at the number in a thread:

```rust
let mut last = ROUNDS.load(Relaxed);
loop {
    // Longer than one round can take, with the longest flash write in it.
    cx.sleep(Duration::from_millis(1_000));
    let now = ROUNDS.load(Relaxed);
    assert!(now != last, "core 1 hangs");
    last = now;
}
```

## What it costs

A program without the feature stays the same to the byte. With it, each critical section also asks which core it is on. `kernel-test` got 3,360 bytes of instruction RAM and 2,252 bytes of other code and constants larger by that, without starting core 1. The cache of core 1 takes 32 KiB that no program can use anyway.

Measured on [a board](../../../../../benchmarks/second-core-esp32.txt):

| What | Time |
|---|---|
| From `start` until your function runs | 0.7 ms. `start` itself returns after about 1.6 ms |
| Stop core 1 for flash, and let it go on | 4.5 µs and 2.8 µs |
| A check of a label code, on either core | 242 ms. If core 1 does it, core 0 keeps all of its time |

Two cores share one flash chip. If both need code or constants all the time that are not in their caches, each gets about half of its speed.

## A fault of the chip

The chip has a [fault, number 3.15](../../../../../proposals/second-core.md#fault-315-in-detail), by which both cores can lock up while both use their caches. It concerns the revisions 3.0 and 3.1. Auris has Espressif's repair for it built in, and you do not have to do anything: every 20 ms, a timer interrupts both cores and lets them wait for each other for a moment.

- **It costs** 0.07 % of each core. An interrupt on core 0 can come about 14 µs later because of it.
- **It uses** timer 0 of timer group 1 of the chip, so your program cannot have that one.
- **It is not proven.** We tried to raise the fault on the board without the repair, and it never came. So no test shows that the repair works, or that the fault cannot come. If it does, both cores should stand still for at most 20 ms.

## The names

::api-inside ports/esp32/kernel/src/second_core.rs start

::api-inside ports/esp32/kernel/src/second_core.rs SecondCoreCx

::api-inside ports/esp32/kernel/src/second_core.rs SecondCoreStack

::api-inside ports/esp32/kernel/src/second_core.rs stack_use
