# Semaphore and Mutex

Both make a thread wait until it is its turn, for two different reasons:

| | Semaphore | Mutex |
|---|---|---|
| Think of | A bowl of tokens | The key to a room |
| It says | "Something happened" or "there is one left" | "I am working on this data" |
| Who gives it back | Anyone, also an interrupt handler | Only the thread that has it |
| Holds data | No | Yes, and nobody reaches the data without the key |

[Primitives](/docs/kernel/primitives.md) helps to choose.

## `Semaphore`

```rust
pub struct Semaphore { /* private */ }
```

A number of permits that threads can take, give back and wait for. Waiters get them in order of priority, and nobody can take one that was handed to a waiter.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/kernel/src/sync.rs#L39)

### `Semaphore::new`

```rust
pub const fn new(count: u32) -> Self
```

`count` permits are there at the start. With 0, the first `acquire` waits for a `release`.

### `Semaphore::with_max`

```rust
pub const fn with_max(count: u32, max: u32) -> Self
```

Releases beyond `max` are dropped. A maximum of 1 makes a binary semaphore.

`count` must not be above `max`.

### `Semaphore::acquire`

```rust
pub fn acquire(&self, _cx: &ThreadCx, deadline: Deadline) -> Result<(), TimedOut>
```

Takes a permit, and waits for one if there is none. `TimedOut` means that none came before the deadline.

### `Semaphore::try_acquire`

```rust
pub fn try_acquire(&self) -> bool
```

Takes a permit if there is one, and never waits. Returns whether it got one. It needs no context, so interrupt handlers can use it too.

### `Semaphore::release`

```rust
pub fn release(&self, _cx: &ThreadCx) -> bool
```

Returns false if the semaphore was already full.

Adds a permit, or hands it to the most urgent thread that waits.

### `Semaphore::release_from_isr`

```rust
pub fn release_from_isr(&self, _cx: &IsrCx) -> bool
```

The same from an interrupt handler.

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

## `Mutex`

```rust
pub struct Mutex<T> { /* private */ }
```

Protects data that threads share. While a more urgent thread waits, the holder runs at
that thread's priority, so nothing in between can hold it up.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/kernel/src/sync.rs#L190)

### `Mutex::new`

```rust
pub const fn new(value: T) -> Self
```

`value` is the data that it protects.

### `Mutex::lock`

```rust
pub fn lock(&self, _cx: &ThreadCx, deadline: Deadline) -> Result<MutexGuard<'_, T>, TimedOut>
```

Panics if this thread already holds the mutex.

Waits until no other thread has it, and returns a guard. The guard gives access to the data, and unlocks the mutex when it goes away. `TimedOut` means that the holder kept it past the deadline.

```rust
static LEVEL: Mutex<u32> = Mutex::new(0);

fn fill(cx: &ThreadCx) -> Result<(), TimedOut> {
    let mut level = LEVEL.lock(cx, Deadline::NEVER)?;
    *level += 1;
    Ok(())
}
```

Interactive on the website: Change the work of the sensor, with and without inheritance, to see how long the pump waits for a mutex that a less urgent thread holds.

## `MutexGuard`

```rust
pub struct MutexGuard<'a, T> { /* private */ }
```

Unlocks the mutex when dropped. It cannot move to another thread.

Use it like a reference to the data: `*guard` reads and writes it. Keep it for as short as possible, because others wait meanwhile.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/kernel/src/sync.rs#L216)

## `RecursiveMutex`

```rust
pub struct RecursiveMutex(/* private */);
```

A mutex that its holder may lock again. It protects no data itself, because two locks
in one thread would give two mutable references. Made for the radio driver.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/kernel/src/sync.rs#L244)

### `RecursiveMutex::new`

```rust
pub const fn new() -> Self
```

Nobody holds it at first.

### `RecursiveMutex::lock`

```rust
pub fn lock(&self, _cx: &ThreadCx, deadline: Deadline) -> Result<(), TimedOut>
```

Waits until no other thread has it. The holder can lock it again at once. Each `lock` needs one `unlock`.

### `RecursiveMutex::unlock`

```rust
pub fn unlock(&self, _cx: &ThreadCx)
```

Panics if this thread does not hold the mutex.

Undoes one `lock`. The mutex is free after the last one.
