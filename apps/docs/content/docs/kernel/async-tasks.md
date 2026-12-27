---
description: Run async tasks of the Embassy project inside a thread of the kernel.
branch: main
code:
  - crates/async/src/lib.rs
  - crates/async/tests/run.rs
  - examples/esp32/async-test/src/main.rs
---

# Async tasks

`auris-async` runs async tasks inside a kernel thread. It uses the executor of the [Embassy](https://embassy.dev) project. The [Bluetooth host](../connect/host.md) runs this way.

**It is not part of the `auris` package yet.** So far, only examples in the repository use it.

```rust
static STACK: Stack<16384> = Stack::new();
static MAIN: Thread = Thread::new("main", Priority::new(10), &STACK, main);
auris::app!(MAIN);

fn main(cx: ThreadCx) -> ! {
    auris_async::run(&cx, |spawner| spawner.spawn(blink().unwrap()))
}

#[embassy_executor::task]
async fn blink() {
    loop {
        Timer::after_millis(500).await;
        println!("half a second");
    }
}
```

`run` never returns. The function that it takes spawns the first tasks.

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

## What was tested

On the computer, with a simulated chip: two executors, timers, and wake-ups from a thread, from a handler, and with interrupts masked. On the ESP32, `async-test` passed. It checks that two loops of 100 timers each, side by side in one task, never come early and are less than 1 ms late, that a handler wakes a task within 1 ms, and that a less urgent thread gets at least 90 of 100 ms while the task sleeps.

```bash
scripts/run.sh async-test 60 "async-test: ok"
```
