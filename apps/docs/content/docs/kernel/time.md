---
description: Instants, durations and deadlines in microseconds, and how to sleep without drifting.
branch: main
code: [crates/kernel/src/time.rs, crates/kernel/src/port.rs, crates/kernel/src/sched.rs]
---

# Time and deadlines

Time is a 64-bit number of microseconds since the start. It does not wrap in practice. [Duration, Instant and Deadline](reference/time.md) explains each call.

| Type | What it is | How to make one |
|---|---|---|
| `Instant` | A point in time | `cx.now()`, `Instant::from_micros` |
| `Duration` | A length of time | `Duration::from_micros`, `Duration::from_millis` |
| `Deadline` | How long a call may block | `Deadline::NOW`, `Deadline::NEVER`, `Deadline::at(instant)` |

An `Instant` plus a `Duration` is an `Instant`. The difference of two instants is a `Duration`, or zero if the second is in fact later. Both have `as_micros()`.

## Sleep at a steady pace

`sleep` waits from now on, so the time that the work takes is added to every round. For a steady pace, work out the next time and use `sleep_until`:

```rust
fn sample(cx: ThreadCx) -> ! {
    let mut next = cx.now();
    loop {
        // ... work that takes a while ...
        next += Duration::from_millis(100);
        cx.sleep_until(next);
    }
}
```

If the time has already passed, `sleep_until` returns at once.

## Deadlines

Every call that waits for something takes a deadline:

```rust
let until = Deadline::at(cx.now() + Duration::from_millis(500));
match READY.acquire(&cx, until) {
    Ok(()) => { /* it came */ }
    Err(TimedOut) => { /* it did not come in time */ }
}
```

- `Deadline::NOW` does not wait at all.
- `Deadline::NEVER` waits for as long as it takes. On the ESP32, so does every deadline from 142 years after the start on.
- `TimedOut` is an ordinary result, not a fault.

A deadline is a point in time and not a length. So a function can pass the same deadline to several calls, and all of them together end in time.

## No tick

The kernel has no timer that interrupts again and again. It sets one alarm, for the earliest deadline of all waiting threads. If the running thread shares its priority with others, the end of its turn counts too.
