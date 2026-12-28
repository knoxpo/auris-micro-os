---
description: What a thread context is, why calls ask for it, and how to name and watch a thread.
branch: phase/4-ota-core
code: [crates/kernel/src/thread.rs, crates/kernel/src/sched.rs]
---

# ThreadCx, IsrCx and ThreadId

A **context** is a pass. The kernel gives a `ThreadCx` to each thread and an `IsrCx` to each interrupt handler. It holds no data. It only proves where the code runs.

The reason: a thread may wait, because others run meanwhile. An interrupt handler must not wait, because it holds up everything. So each call that may wait asks for a `&ThreadCx`. A handler has none, and the mistake does not compile.

::demo who-may-wait Choose where the code runs to see which calls compile.

A function of yours that waits needs the pass too. Hand it on as a reference:

```rust
fn blink(cx: &ThreadCx, times: u32) {
    for _ in 0..times {
        cx.sleep(Duration::from_millis(250));
    }
}

fn lamp(cx: ThreadCx) -> ! {
    loop {
        blink(&cx, 3);
        cx.sleep(Duration::from_millis(1000));
    }
}
```

::api crates/kernel/src/thread.rs ThreadCx
- ThreadCx= Proof of running in a thread. Every call that may block asks for one. An interrupt handler has none, so a blocking call in an interrupt does not compile. A `ThreadCx` cannot be sent to another thread.
- new: The threads of a program get theirs as an argument and never call this.
- now: The time since the start, as an `Instant`.
- sleep_until: Lets other threads run until this time. If it has passed, the call returns at once.
- sleep: Lets other threads run for this long, counted from now. For a steady pace, use `sleep_until`.
- id: The `ThreadId` of this thread, for others that want to notify it.

::api crates/kernel/src/thread.rs IsrCx
- IsrCx: The package `auris` gives programs no interrupt handlers of their own yet, so today only ports and drivers of the system meet it.

::api crates/kernel/src/sched.rs ThreadId
- ThreadId: `ThreadCx::id` and `spawn_raw` return one.
- notify_from_isr: The same from an interrupt handler.
- set_priority: Changes the priority that the thread asked for. If it now holds a mutex that a more urgent thread waits for, it still runs at the priority of that thread. Does nothing if the thread has ended.
- priority: `None` if the thread has ended.

::api crates/kernel/src/thread.rs info
- info: Slots go from 0 to `MAX_THREADS` - 1. It counts through the unused part of the stack, so it is for reports and not for work in a hurry.

```rust
fn report(cx: ThreadCx) -> ! {
    loop {
        for index in 0..MAX_THREADS {
            if let Some(thread) = info(index) {
                println!("{}: {} of {} bytes", thread.name, thread.stack_used, thread.stack_size);
            }
        }
        cx.sleep(Duration::from_millis(10_000));
    }
}
```

::api crates/kernel/src/thread.rs ThreadInfo
