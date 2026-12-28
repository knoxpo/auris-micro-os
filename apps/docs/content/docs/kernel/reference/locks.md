---
description: Semaphores to signal, and mutexes to protect data, with each call.
branch: main
code: [crates/kernel/src/sync.rs]
---

# Semaphore and Mutex

Both make a thread wait until it is its turn, for two different reasons:

| | Semaphore | Mutex |
|---|---|---|
| Think of | A bowl of tokens | The key to a room |
| It says | "Something happened" or "there is one left" | "I am working on this data" |
| Who gives it back | Anyone, also an interrupt handler | Only the thread that has it |
| Holds data | No | Yes, and nobody reaches the data without the key |

[Primitives](../primitives.md) helps to choose.

::api crates/kernel/src/sync.rs Semaphore
- Semaphore= A number of permits that threads can take, give back and wait for. Waiters get them in order of priority, and nobody can take one that was handed to a waiter.
- new: `count` permits are there at the start. With 0, the first `acquire` waits for a `release`.
- with_max: `count` must not be above `max`.
- acquire: Takes a permit, and waits for one if there is none. `TimedOut` means that none came before the deadline.
- try_acquire: Takes a permit if there is one, and never waits. Returns whether it got one. It needs no context, so interrupt handlers can use it too.
- release: Adds a permit, or hands it to the most urgent thread that waits.
- release_from_isr: The same from an interrupt handler.

```rust
static READY: Semaphore = Semaphore::new(0);

fn producer(cx: &ThreadCx) {
    READY.release(cx);
}

fn consumer(cx: &ThreadCx) {
    if READY.acquire(cx, Deadline::NEVER).is_ok() {
        println!("something happened");
    }
}
```

::api crates/kernel/src/sync.rs Mutex
- new: `value` is the data that it protects.
- lock: Waits until no other thread has it, and returns a guard. The guard gives access to the data, and unlocks the mutex when it goes away. `TimedOut` means that the holder kept it past the deadline.

```rust
static LEVEL: Mutex<u32> = Mutex::new(0);

fn fill(cx: &ThreadCx) -> Result<(), TimedOut> {
    let mut level = LEVEL.lock(cx, Deadline::NEVER)?;
    *level += 1;
    Ok(())
}
```

::demo priority-inheritance Change the work of the sensor, with and without inheritance, to see how long the pump waits for a mutex that a less urgent thread holds.

::api crates/kernel/src/sync.rs MutexGuard
- MutexGuard: Use it like a reference to the data: `*guard` reads and writes it. Keep it for as short as possible, because others wait meanwhile.

::api crates/kernel/src/sync.rs RecursiveMutex
- new: Nobody holds it at first.
- lock: Waits until no other thread has it. The holder can lock it again at once. Each `lock` needs one `unlock`.
- unlock: Undoes one `lock`. The mutex is free after the last one.
