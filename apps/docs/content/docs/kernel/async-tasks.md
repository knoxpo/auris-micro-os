---
description: Run async tasks of the Embassy project inside a thread of the kernel.
branch: main
code:
  - crates/auris/src/lib.rs
  - crates/async/src/lib.rs
  - crates/async/tests/run.rs
  - examples/esp32/async-test/src/main.rs
---

# Async tasks

Async tasks run inside a kernel thread, on the executor of the [Embassy](https://embassy.dev) project. The [Bluetooth host](../connect/host.md) runs this way.

They need the feature `async` of the `auris` package, and no other package:

```toml
[dependencies]
auris = { package = "auris-os", git = "https://github.com/knoxpo/auris-micro-os", tag = "v0.1.0-preview.1", features = ["esp32", "async"] }
```

```rust
use auris::{Spawner, embassy_time::Timer, println};

#[auris::main(priority = 10, stack = 16384)]
async fn main(spawner: Spawner) {
    spawner.spawn(blink().unwrap());
}

#[auris::task]
async fn blink() {
    loop {
        Timer::after_millis(500).await;
        println!("half a second");
    }
}
```

- **`#[auris::main]` on an `async fn`** makes a thread that runs the function as its first task. It takes [the same settings](../sdk/package.md#threads) as a plain main.
- **Main may return.** The tasks that it has spawned go on.
- **`#[auris::task]`** is Embassy's decorator, and takes the same settings. With `#[auris::task(pool_size = 2)]`, two of the task can run at once.
- `blink()` only makes the task, and `spawn` starts it. `unwrap` panics if as many as `pool_size` run already.

[Decorators and async tasks](../sdk/reference/decorators.md#for-async-tasks) has each of these names with its details.

Embassy's packages come through `auris`, in the versions that were tested together: `auris::embassy_time`, `auris::embassy_sync` and `auris::embassy_futures`. The small packages below them are in the `Cargo.lock` of the repository. The first build of a project drops from its own copy what the project does not use. So if you turn the feature on later, copy that file into the project again, and build once without `--locked`.

`embassy_time` has a `Duration` of its own, which is not `auris::Duration`.

## Tasks in a plain thread

An async main gets no `ThreadCx`, because that is what the blocking calls need. A program that has to block first, such as to start the radio, has a plain main that ends with `run_tasks`:

```rust
#[auris::main(priority = 10, stack = 16384)]
fn main(cx: ThreadCx) -> ! {
    // Calls that block go here.
    auris::run_tasks(&cx, |spawner| spawner.spawn(blink().unwrap()))
}
```

`run_tasks` never returns. The function that it takes spawns the first tasks. Any other thread can run tasks of its own in the same way.

## Threads and tasks

| | Threads | Async tasks |
|---|---|---|
| Who runs | The most urgent one, at any moment | Each until its next `.await` |
| Interrupt each other | Yes, by priority | Never, inside one executor |
| Stack | One for each | One for all tasks of the thread |

- More urgent threads interrupt the executor like any other thread.
- While no task has anything to do, the thread sleeps in the kernel, and less urgent threads run.
- Several threads can each run an executor of their own.

## Time and wake-ups

`embassy-time` gets its time from the kernel's clock, so `Timer` and `Ticker` work in tasks. `critical-section` masks the same interrupts as the kernel. So packages that build on these two work without knowing Auris.

A task can be woken from another task, from a thread and from an interrupt handler. The signals and channels of `embassy-sync` do that.

## One rule

**A task must not call the blocking functions of the kernel**, such as `cx.sleep` or `Semaphore::acquire`. All tasks of its thread would wait too. Nothing checks this yet.

## What it costs

The feature is off by default. Without it, a program stays the same to the byte. With it, and with nothing async in the program, `hello` grew by 148 bytes of flash. The small program from the top of this page has 43,700 bytes of flash, 2,096 more than `hello`, and its stack is 16 KiB instead of 4.

## What was tested

On the computer, with a simulated chip: two executors, timers, wake-ups from a thread, from a handler, and with interrupts masked, and an async main that returns while its tasks go on. `async-test` passes on the ESP32 and in the emulator, [also with the decorators](../../../../../benchmarks/decorators-esp32.txt). It checks that two loops of 100 timers each, side by side in one task, never come early and are less than 1 ms late, that a handler wakes a task within 1 ms, and that a less urgent thread gets at least 90 of 100 ms while the task sleeps.

```bash
scripts/run.sh async-test 60 "async-test: ok"
```
