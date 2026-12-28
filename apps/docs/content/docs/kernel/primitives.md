---
description: Semaphores, mutexes, queues, event flags and notifications, and which one to use.
branch: main
code: [crates/kernel/src/sync.rs, crates/kernel/src/thread.rs]
---

# Primitives

Primitives let threads and interrupts work together. All of them live in statics and need no memory at run time. Each call is explained in [Semaphore and Mutex](reference/locks.md) and [Queue and EventFlags](reference/messages.md).

| To | Use |
|---|---|
| Say that something happened, or count it | [`Semaphore`](#semaphore) |
| Protect data that threads share | [`Mutex`](#mutex) |
| Hand over values in order | [`Queue`](#queue) |
| Wait for one or all of several conditions | [`EventFlags`](#event-flags) |
| Wake one certain thread | [Notifications](#notifications) |

Every call that may wait takes a `&ThreadCx` and a [deadline](time.md#deadlines). If several threads wait, the most urgent one goes first, and among equals the one that came first.

## Semaphore

```rust
static READY: Semaphore = Semaphore::new(0);

READY.release(&cx);                          // in one thread
READY.acquire(&cx, Deadline::NEVER)?;        // in another
```

A permit goes straight to a waiting thread, so nobody else can take it in between. `Semaphore::with_max(0, 1)` makes a binary one: releases beyond the maximum are dropped, and `release` returns `false`. `try_acquire` never waits.

## Mutex

```rust
static LEVEL: Mutex<u32> = Mutex::new(0);

{
    let mut level = LEVEL.lock(&cx, Deadline::NEVER)?;
    *level += 1;
} // unlocked here
```

`lock` returns a guard, and the mutex is unlocked when the guard goes away. A guard cannot move to another thread. A thread that locks the same mutex twice panics.

**Priority inheritance.** While a more urgent thread waits for a mutex, its holder runs at the priority of that thread. So a thread in between cannot hold up the urgent one. This also works along a chain, when the holder itself waits for another mutex.

::demo priority-inheritance Change the work of the sensor, with and without inheritance, to see how long the pump waits for a mutex that a less urgent thread holds.

```steps Three threads and one mutex
# low locks the mutex | Priority 5
# high wants it and has to wait | Priority 20
- Without inheritance: A thread of priority 10 could now hold up low, and with it high.
# * low runs at priority 20 | Until it unlocks the mutex
# low unlocks | The mutex goes straight to high, and low is back at priority 5
# high runs
```

`RecursiveMutex` can be locked again by its holder. It protects no data itself, because two locks would give two mutable references to it.

## Queue

```rust
static SAMPLES: Queue<u16, 8> = Queue::new();

SAMPLES.send(&cx, 42, Deadline::NEVER);
let sample = SAMPLES.receive(&cx, Deadline::NEVER)?;
```

A queue has a fixed number of places, here 8. `send` waits while it is full. If there is no room in time, it returns `Full` with the item, so nothing is lost.

## Event flags

```rust
const WATER: u32 = 1 << 0;
const POWER: u32 = 1 << 1;
static STATE: EventFlags = EventFlags::new();

STATE.set(&cx, WATER);
let got = STATE.wait(&cx, Wait::All(WATER | POWER), Deadline::NEVER)?;
```

There are 32 flags. `Wait::Any` ends when one of the given flags is set, and `Wait::All` when all of them are. Flags stay set until somebody calls `clear`. A wait that they ended stays ended, even if they are cleared before the thread runs.

## Notifications

Each thread has 32 bits of its own, without a separate object:

```rust
let bits = cx.wait_notification(Deadline::NEVER)?;   // in the thread
worker.notify(&cx, 0b1);                             // in another, with its ThreadId
```

`wait_notification` returns all bits that were set since the last time, and clears them.

## From interrupts

An interrupt handler must not wait, so it has calls of its own. They take an `&IsrCx`:

| Primitive | Calls for interrupts |
|---|---|
| `Semaphore` | `release_from_isr` |
| `Queue` | `try_send`, `try_receive` |
| `EventFlags` | `set_from_isr` |
| `ThreadId` | `notify_from_isr` |

Code that does not know whether it runs in a thread or in a handler can use `notify_from_anywhere`. It takes no proof of either. The waker of an [async task](async-tasks.md) does. In the package `auris-kernel`, `ThreadId` has it.

A mutex has none, because an interrupt cannot wait for its holder.
