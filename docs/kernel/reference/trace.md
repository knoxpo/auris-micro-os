# Trace calls

These are in the module `trace` of the package `auris-kernel`, and exist only with its feature `trace`. [Trace](/docs/kernel/trace.md) shows how to use them.

## `start`

```rust
pub fn start()
```

Forgets the old trace and records a new one.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/kernel/src/trace.rs#L61)

## `stop`

```rust
pub fn stop()
```

Ends the recording. The entries stay until the next `start`.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/kernel/src/trace.rs#L68)

## `entries`

```rust
pub fn entries() -> impl Iterator<Item = Entry>
```

The recorded entries, oldest first. Stop the trace before reading it.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/kernel/src/trace.rs#L73)

## `Entry`

```rust
pub struct Entry {
    /// From the port's fastest counter, which may wrap.
    pub at: u32,
    /// The thread, as for [`crate::info`].
    pub thread: u8,
    pub event: Event,
}
```

One thing that happened, with its time and its thread.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/kernel/src/trace.rs#L21)

## `Event`

```rust
pub enum Event {
    Run,
    Block,
    Wake,
    Priority(u8),
}
```

What happened to the thread.

**Variants**

| Name | What it is |
|---|---|
| `Run` | The thread started to run. |
| `Block` | It waits for something. |
| `Wake` | It can run again. |
| `Priority` | Its priority is now this, by request or by inheritance. |

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/kernel/src/trace.rs#L9)
