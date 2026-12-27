---
description: Record what the scheduler does, event by event.
branch: main
code: [crates/kernel/src/trace.rs, crates/kernel/Cargo.toml]
---

# Trace

With the feature `trace`, the kernel records what the scheduler does. It is off by default, because it makes every critical section a little longer.

| Event | Meaning |
|---|---|
| `Run` | The thread started to run |
| `Block` | It waits for something |
| `Wake` | It can run again |
| `Priority(n)` | Its priority is now `n`, by request or by inheritance |

Each entry has the event, the number of the thread as for `info`, and the time from the fastest counter of the chip. That counter may wrap.

```rust
use auris_kernel::{info, trace};

trace::start();
// ... what you want to look at ...
trace::stop();

for entry in trace::entries() {
    let name = info(entry.thread as usize).map_or("ended", |thread| thread.name);
    println!("{} {name}: {:?}", entry.at, entry.event);
}
```

The trace holds the last 256 events. `start` forgets the old ones. Stop it before you read it.

`trace` is a feature of `auris-kernel`, and the `auris` package does not pass it on. The tests of the kernel use it to show [priority inheritance](primitives.md#mutex).
