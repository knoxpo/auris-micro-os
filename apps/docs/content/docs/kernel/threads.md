---
description: How to declare threads, how the kernel chooses the one that runs, and what a thread can ask for.
branch: phase/4-ota-core
code: [crates/kernel/src/thread.rs, crates/kernel/src/sched.rs]
---

# Threads and the ready queue

A thread has a name, a priority, a stack and an entry function that never returns. New to these? [Thread, Stack and Priority](reference/threads.md) explains each one with a picture. A decorator above the function makes all of it:

```rust
use auris::ThreadCx;

#[auris::main(priority = 20, stack = 4096, threads = [screen])]
fn pump(cx: ThreadCx) -> ! {
    loop {
        // ...
    }
}

#[auris::thread(priority = 5, stack = 2048)]
fn screen(cx: ThreadCx) -> ! {
    loop {
        // ...
    }
}
```

`#[auris::main]` is the first thread, and lists the others. [The auris package](../sdk/package.md#threads) describes both decorators, and [`app!`](../sdk/package.md#app) is for a thread that is declared without them.

- **The name** is that of the function.
- **Priority** is 1 to 31, and a higher number wins. 0 belongs to the idle thread. A wrong number does not compile.
- **The stack** is a multiple of 16 bytes, and at least 1024. Each thread needs its own: two threads with the same stack stop the start with a panic.
- **There is room for 32 threads.** The system keeps two of them, so a program can have up to 30, main included. More do not compile.

## Which thread runs

Every thread that can run is in the list for its priority, the running one included. The kernel runs the first thread of the highest list that is not empty.

- A more urgent thread that wakes up takes over at once.
- Threads of equal priority take turns of 10 ms.
- A thread that was interrupted by a more urgent one keeps its place and the rest of its turn.

::demo kernel-ready-queue Wake threads and let them wait to see which one runs. A more urgent thread takes over at once, and threads of the same priority take turns.

```states The states of a thread. Choose one to see what can happen next
# * Ready @ 0,1 | It can run, and is in the list of its priority
- Running: It is the first thread of the highest list
# Running @ 1,1 | It has the processor
- Ready: A more urgent thread wakes up, its turn of 10 ms ends, or it gives way
- Blocked: It waits for time, a permit, a mutex, a queue, flags or a notification
- Ended: It calls exit
# Blocked @ 1,0 | It is in no list until something wakes it
- Ready: What it waits for has come, or its deadline has passed
# Ended @ 2,1 | Its place is free for another thread
```

If a thread never waits, no thread with a lower priority runs. So urgent threads should do little and then wait for the next event.

## What a thread can ask for

The entry function gets a `ThreadCx`. Every call that may block needs a reference to it.

| Call | What it does |
|---|---|
| `cx.now()` | The time since the start |
| `cx.sleep(time)`, `cx.sleep_until(instant)` | Waits. See [time and deadlines](time.md) |
| `cx.give_way()` | Lets others of the same priority go first |
| `cx.id()` | Its own `ThreadId` |
| `cx.wait_notification(deadline)` | Waits for a [notification](primitives.md#notifications) |
| `cx.exit()` | Ends the thread and frees its place |

A thread that holds a mutex cannot end. `exit` panics then, because nobody could ever unlock it.

With a `ThreadId`, others can `notify` the thread, read its `priority()`, change it with `set_priority`, or ask whether it `is_blocked()`. If the thread has ended, its ID reaches nobody, also when another thread has taken its place.

## Stacks

The kernel fills each stack with a pattern before the thread starts. That has two uses:

- **At every switch**, it checks the last 32 bytes. If the thread has written there, the system stops with the panic `thread pump has overrun its stack`.
- **`auris::info(index)`** tells how much of its stack a thread has ever used, with its name, its priority and whether it waits.

The check happens at a switch, not at the moment of the overflow. A function that skips the last 32 bytes, for example with a large array, is not noticed.

## Threads from raw parts

`auris::spawn_raw` adds a thread while the system runs, from a pointer to its stack. It is `unsafe`, because the caller has to promise that the memory belongs to that thread until it ends.
