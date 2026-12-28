---
description: What a duration, an instant and a deadline are, and how they fit together.
branch: main
code: [crates/kernel/src/time.rs]
---

# Duration, Instant and Deadline

Three types for time, so that they cannot be mixed up:

```map Which type is which. Choose one to see what it is made from
# Duration @ 0,0 | A length: 500 ms
# Instant @ 0,1 | A point: 12 s after the start
- Duration: An instant plus a duration is a later instant
# Deadline @ 1,1 | A limit: until then, and no longer
- Instant: Deadline::at takes an instant
```

Think of a kitchen. "Ten minutes" is a duration. "Half past six" is an instant. "I will wait until half past six" is a deadline.

```rust
fn measure(cx: &ThreadCx) {
    let start: Instant = cx.now();
    cx.sleep(Duration::from_millis(20));
    let took: Duration = cx.now() - start;
    println!("{} us", took.as_micros());
}
```

[Time and deadlines](../time.md) shows them at work.

::api crates/kernel/src/time.rs Duration
- Duration: A length of time, counted in whole microseconds.
- from_micros: So many microseconds. 1,000,000 of them are one second.
- from_millis: So many milliseconds. 1000 of them are one second.
- as_micros: The length in microseconds. Divide by 1000 for milliseconds.

::demo steady-pace Change how long the work takes, to see why a loop that must keep time adds a duration to an instant and uses sleep_until.

::api crates/kernel/src/time.rs Instant
- Instant: A point in time, counted in microseconds since the start of the chip. `ThreadCx::now` returns the present one. It is no time of day: the chip does not know what date it is.
- from_micros: The point so many microseconds after the start.
- as_micros: How many microseconds after the start it is.

Instants and durations can be calculated with:

| Write | Get |
|---|---|
| `instant + duration` | A later `Instant` |
| `instant += duration` | The same, in place |
| `later - earlier` | The `Duration` between them. Zero if `earlier` is in fact later |
| `a < b` | Whether `a` comes first |

::api crates/kernel/src/time.rs Deadline
- Deadline: Each call that may wait takes one. It is a point in time and no length, so several calls in a row can share it, and all of them together end in time.
- at: Wait until this instant at most.

```rust
fn half_a_second(cx: &ThreadCx, ready: &Semaphore) -> bool {
    let until = Deadline::at(cx.now() + Duration::from_millis(500));
    ready.acquire(cx, until).is_ok()
}
```

::api crates/kernel/src/time.rs TimedOut
