# Start and flash windows

The package `auris` starts the kernel and answers for the chip, so a program does not need this page. It is for those who write a port, a driver of the system or a test. All names are in the package `auris-kernel`, except `run`.

## `start`

```rust
pub fn start(threads: &'static [&'static Thread]) -> !
```

Starts the kernel with these threads. The boot code calls it once, with interrupts
masked. Panics if two threads share a stack, there are too many, or it already ran.

With the package `auris`, `#[auris::main]` and `app!` lead here.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/kernel/src/thread.rs#L309)

## `current_index`

```rust
pub fn current_index() -> Option<usize>
```

The number of the running thread, as for `info`, if the kernel has started.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/kernel/src/thread.rs#L377)

## `stack_check`

```rust
pub fn stack_check() -> Option<&'static str>
```

Returns the name of the running thread if it has overrun its stack. The port asks at
every switch.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/kernel/src/thread.rs#L415)

## `flash_window`

```rust
pub fn flash_window<R>(_cx: &ThreadCx, operation: impl FnOnce() -> R) -> R
```

Runs one flash operation while nothing else uses flash, and tells the listener before and after.
Keep it to one sector or page, so that urgent work gets in between two of them.

`operation` must not call the kernel.

[Flash windows](/docs/kernel/flash-windows.md) explains why the system has to stand still.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/kernel/src/window.rs#L23)

## `on_flash_window`

```rust
pub fn on_flash_window(_cx: &ThreadCx, listener: Option<fn(FlashWindow)>)
```

Sets the function that hears about every flash window, in the thread that opens it.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/kernel/src/window.rs#L46)

## `longest_flash_window`

```rust
pub fn longest_flash_window(_cx: &ThreadCx) -> Duration
```

How long the longest flash window so far has lasted.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/kernel/src/window.rs#L51)

## `FlashWindow`

```rust
pub enum FlashWindow {
    Opens,
    Closed(Duration),
}
```

What a listener hears about a flash operation.

**Variants**

| Name | What it is |
|---|---|
| `Opens` | Threads and handlers that may use flash are about to stop. |
| `Closed` | They were stopped for this long. |

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/kernel/src/window.rs#L12)

## `processor_time`

```rust
pub fn processor_time(index: usize) -> u64
```

The processor time of the thread in slot `index` so far, in microseconds. 0 for a free slot.

Only with the feature `times` of `auris-kernel`. With the package `auris`, [`auris inspect tasks`](/docs/cli/tasks.md) shows it.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/kernel/src/times.rs#L57)

## `slept`

```rust
pub fn slept(us: u64)
```

The chip slept for `us` microseconds on behalf of the running thread, and the clock was moved on by as much.
That time counts to no thread.

Call it before the next switch, with interrupts masked since the clock was moved.

Only with the feature `times`. It is for a port that sleeps in a thread and not in the idle thread.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/kernel/src/times.rs#L49)

## `NAME`

```rust
pub const NAME: &str = "Auris Micro OS";
```

The name of the system, for the first line that it prints.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/kernel/src/lib.rs#L29)

## `VERSION`

```rust
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
```

The version of the kernel package.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/kernel/src/lib.rs#L30)

**For a port.** [Ports](/docs/kernel/ports.md) lists what a chip has to bring. These are the calls in the other direction, in the module `port`:

## `on_switch`

```rust
pub fn on_switch(old_stack: usize) -> usize
```

Saves the stack pointer of the thread that was running and returns that of the thread
to run now. Called by the port with kernel interrupts masked, on a stack that belongs
to neither thread or below everything it saved.

The very first call, when no thread was running, forgets the argument.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/kernel/src/port.rs#L60)

## `on_alarm`

```rust
pub fn on_alarm() -> bool
```

Wakes threads whose deadline has passed. Returns whether a switch is due.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/kernel/src/port.rs#L69)

## `switch_due`

```rust
pub fn switch_due() -> bool
```

Whether an interrupt handler made a switch necessary. The port asks before it returns
from an interrupt.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/kernel/src/port.rs#L86)

## `now`

```rust
pub fn now() -> u64
```

Microseconds since reset, for code without a context.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/kernel/src/port.rs#L97)

**For async tasks.** This one is in the package `auris-async`. Programs know it as `run_tasks`. [Async tasks](/docs/kernel/async-tasks.md) has an example.

## `run`

```rust
pub fn run(cx: &ThreadCx, init: impl FnOnce(Spawner)) -> !
```

Runs async tasks in this thread for good. `init` spawns the first ones.

It never returns, so call it last in the entry function of a thread.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/async/src/lib.rs#L24)
