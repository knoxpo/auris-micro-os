---
description: Every name of the kernel with what it is, and where it is explained.
branch: main
code: [crates/kernel/src/lib.rs, crates/auris/src/lib.rs]
---

# All kernel names

This reference explains each type and each call: what it is, what it takes, what it returns and when it fails. The signatures and most of the text come straight from the code.

Programs get nearly all of these names from the package `auris`. The few that only `auris-kernel` has are on [Start and flash windows](system.md).

::api-index kernel/reference

## How to read an entry

```rust
pub fn acquire(&self, _cx: &ThreadCx, deadline: Deadline) -> Result<(), TimedOut>
```

- `&ThreadCx`: only a thread can make this call. With `&IsrCx`, only an interrupt handler can. See [who may call what](context.md).
- `Deadline`: the call may wait, and this says for how long. See [time](time.md#deadline).
- `Result`: the call can end in two ways, and the program has to say what it does in each.
- `const fn`: the call can fill a `static`, before the program starts.
- `-> !`: the function never returns.

In the code on these pages, a name with a dotted line leads to its explanation.
