# Duration, Instant and Deadline

Three types for time, so that they cannot be mixed up:

Which type is which. Choose one to see what it is made from:

- **Duration**: A length: 500 ms
- **Instant**: A point: 12 s after the start
   - uses Duration: An instant plus a duration is a later instant
- **Deadline**: A limit: until then, and no longer
   - uses Instant: Deadline::at takes an instant

Think of a kitchen. "Ten minutes" is a duration. "Half past six" is an instant. "I will wait until half past six" is a deadline.

```rust
fn measure(cx: &ThreadCx) {
    let start: Instant = cx.now();
    cx.sleep(Duration::from_millis(20));
    let took: Duration = cx.now() - start;
    println!("{} us", took.as_micros());
}
```

[Time and deadlines](/docs/kernel/time.md) shows them at work.

## `Duration`

```rust
pub struct Duration(/* private */);
```

A length of time, counted in whole microseconds.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/kernel/src/time.rs#L9)

### `Duration::from_micros`

```rust
pub const fn from_micros(us: u64) -> Self
```

So many microseconds. 1,000,000 of them are one second.

### `Duration::from_millis`

```rust
pub const fn from_millis(ms: u64) -> Self
```

So many milliseconds. 1000 of them are one second.

### `Duration::as_micros`

```rust
pub const fn as_micros(self) -> u64
```

The length in microseconds. Divide by 1000 for milliseconds.

Interactive on the website: Change how long the work takes, to see why a loop that must keep time adds a duration to an instant and uses sleep_until.

## `Instant`

```rust
pub struct Instant(/* private */);
```

A point in time, counted in microseconds since the start of the chip. `ThreadCx::now` returns the present one. It is no time of day: the chip does not know what date it is.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/kernel/src/time.rs#L6)

### `Instant::from_micros`

```rust
pub const fn from_micros(us: u64) -> Self
```

The point so many microseconds after the start.

### `Instant::as_micros`

```rust
pub const fn as_micros(self) -> u64
```

How many microseconds after the start it is.

Instants and durations can be calculated with:

| Write | Get |
|---|---|
| `instant + duration` | A later `Instant` |
| `instant += duration` | The same, in place |
| `later - earlier` | The `Duration` between them. Zero if `earlier` is in fact later |
| `a < b` | Whether `a` comes first |

## `Deadline`

```rust
pub struct Deadline(/* private */);
```

How long a call may block.

Each call that may wait takes one. It is a point in time and no length, so several calls in a row can share it, and all of them together end in time.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/kernel/src/time.rs#L55)

### `Deadline::NOW`

```rust
pub const NOW: Deadline = Deadline(0);
```

Do not wait at all.

### `Deadline::NEVER`

```rust
pub const NEVER: Deadline = Deadline(u64::MAX);
```

Wait for as long as it takes.

### `Deadline::at`

```rust
pub const fn at(instant: Instant) -> Self
```

Wait until this instant at most.

```rust
fn half_a_second(cx: &ThreadCx, ready: &Semaphore) -> bool {
    let until = Deadline::at(cx.now() + Duration::from_millis(500));
    ready.acquire(cx, until).is_ok()
}
```

## `TimedOut`

```rust
pub struct TimedOut;
```

The deadline passed first. This is an ordinary result, not a fault.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/kernel/src/time.rs#L74)
