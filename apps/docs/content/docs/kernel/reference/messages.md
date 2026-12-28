---
description: Queues that hand over values, and flags that say which conditions hold, with each call.
branch: main
code: [crates/kernel/src/sync.rs]
---

# Queue and EventFlags

A **queue** carries values from one thread to another, in order. **Event flags** are 32 small lamps that are on or off, and a thread can wait for any mix of them.

::demo queue-places Send and receive to see how a queue with four places fills and empties, and what happens at both ends.

```rust
static SAMPLES: Queue<u16, 8> = Queue::new();

fn sensor(cx: &ThreadCx, sample: u16) {
    if let Err(Full(lost)) = SAMPLES.send(cx, sample, Deadline::NOW) {
        println!("no room for {lost}");
    }
}

fn screen(cx: &ThreadCx) {
    if let Ok(sample) = SAMPLES.receive(cx, Deadline::NEVER) {
        println!("{sample}");
    }
}
```

::api crates/kernel/src/sync.rs Queue
- new: The queue is empty at first. `N` has to be at least 1.
- send: Puts the item at the end. Waits while the queue is full.
- receive: Takes the oldest item. Waits while the queue is empty.
- try_send: For interrupt handlers: puts the item at the end if there is room, and never waits.
- try_receive: For interrupt handlers: takes the oldest item if there is one.
- len: How many items are in it now. Another thread can change that at any moment.
- is_empty: Whether there is no item in it now.

::api crates/kernel/src/sync.rs Full
- Full: So nothing is lost: `Full(item)` has it, and the program can try again or drop it.

::api crates/kernel/src/sync.rs EventFlags
- EventFlags: Each flag is one bit of a `u32`, and the program decides what each one means.
- new: All flags are off at first.
- set: Switches these flags on, and wakes each thread whose wait they end. The others stay as they are.
- set_from_isr: The same from an interrupt handler.
- clear: Switches these flags off. It wakes nobody.
- get: Which flags are on now.
- wait: If the flags are on already, it returns at once.

```rust
const WATER: u32 = 1 << 0;
const POWER: u32 = 1 << 1;
static STATE: EventFlags = EventFlags::new();

fn start_pump(cx: &ThreadCx) {
    let both = Wait::All(WATER | POWER);
    if STATE.wait(cx, both, Deadline::NEVER).is_ok() {
        println!("water and power are there");
    }
}
```

::api crates/kernel/src/sync.rs Wait
- Wait: `Any` ends as soon as one of the bits is on, and `All` once every one of them is.
