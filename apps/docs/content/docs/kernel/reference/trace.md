---
description: The calls that record what the scheduler does, and what an entry holds.
branch: main
code: [crates/kernel/src/trace.rs]
---

# Trace calls

These are in the module `trace` of the package `auris-kernel`, and exist only with its feature `trace`. [Trace](../trace.md) shows how to use them.

::api-inside crates/kernel/src/trace.rs start

::api-inside crates/kernel/src/trace.rs stop
- stop: Ends the recording. The entries stay until the next `start`.

::api-inside crates/kernel/src/trace.rs entries

::api-inside crates/kernel/src/trace.rs Entry
- Entry: One thing that happened, with its time and its thread.

::api-inside crates/kernel/src/trace.rs Event
- Event: What happened to the thread.
