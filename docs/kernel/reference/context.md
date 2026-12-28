# ThreadCx, IsrCx and ThreadId

> The code on this page is finished on the branch phase/4-ota-core, and is not in main yet.

A **context** is a pass. The kernel gives a `ThreadCx` to each thread and an `IsrCx` to each interrupt handler. It holds no data. It only proves where the code runs.

The reason: a thread may wait, because others run meanwhile. An interrupt handler must not wait, because it holds up everything. So each call that may wait asks for a `&ThreadCx`. A handler has none, and the mistake does not compile.

Interactive on the website: Choose where the code runs to see which calls compile.

A function of yours that waits needs the pass too. Hand it on as a reference:

```rust
fn blink(cx: &ThreadCx, times: u32) {
    for _ in 0..times {
        cx.sleep(Duration::from_millis(250));
    }
}

fn lamp(cx: ThreadCx) -> ! {
    loop {
        blink(&cx, 3);
        cx.sleep(Duration::from_millis(1000));
    }
}
```

## `ThreadCx`

```rust
pub struct ThreadCx(/* private */);
```

Proof of running in a thread. Every call that may block asks for one. An interrupt handler has none, so a blocking call in an interrupt does not compile. A `ThreadCx` cannot be sent to another thread.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/kernel/src/thread.rs#L75)

### `ThreadCx::exit`

```rust
pub fn exit(self) -> !
```

Ends this thread and frees its place. Its stack is in use until the switch away
from it, so only another thread may reuse that memory. Its variables are not dropped: do
that first for whatever has to be switched off or given back. Panics if it holds a mutex,
because nobody could ever unlock it.

### `ThreadCx::now`

```rust
pub fn now(&self) -> Instant
```

The time since the start, as an `Instant`.

### `ThreadCx::sleep_until`

```rust
pub fn sleep_until(&self, until: Instant)
```

Lets other threads run until this time. If it has passed, the call returns at once.

### `ThreadCx::sleep`

```rust
pub fn sleep(&self, time: Duration)
```

Lets other threads run for this long, counted from now. For a steady pace, use `sleep_until`.

### `ThreadCx::give_way`

```rust
pub fn give_way(&self)
```

Lets others of the same priority go first.

### `ThreadCx::id`

```rust
pub fn id(&self) -> ThreadId
```

The `ThreadId` of this thread, for others that want to notify it.

### `ThreadCx::wait_notification`

```rust
pub fn wait_notification(&self, deadline: Deadline) -> Result<u32, TimedOut>
```

Waits for `ThreadId::notify` and returns all bits set since the last time.

### `ThreadCx::new`

```rust
pub unsafe fn new() -> Self
```

**Safety.** Only in the entry function of a thread made with `spawn_raw`.

The threads of a program get theirs as an argument and never call this.

## `IsrCx`

```rust
pub struct IsrCx(/* private */);
```

Proof of running in an interrupt handler.

The package `auris` gives programs no interrupt handlers of their own yet, so today only ports and drivers of the system meet it.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/kernel/src/thread.rs#L78)

### `IsrCx::give_way`

```rust
pub fn give_way(&self)
```

Ends the turn of the thread that was interrupted.

### `IsrCx::new`

```rust
pub unsafe fn new() -> Self
```

**Safety.** Only for a port, in an interrupt that ends by asking `port::switch_due`.

## `ThreadId`

```rust
pub struct ThreadId { /* private */ }
```

Names a thread. A number that is used again gets a new generation, so an old name
never reaches the wrong thread.

`ThreadCx::id` and `spawn_raw` return one.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/kernel/src/sched.rs#L58)

### `ThreadId::notify`

```rust
pub fn notify(self, _cx: &ThreadCx, bits: u32)
```

Sets bits in a thread's notification. Does nothing if the thread has ended.

### `ThreadId::notify_from_isr`

```rust
pub fn notify_from_isr(self, _cx: &IsrCx, bits: u32)
```

The same from an interrupt handler.

### `ThreadId::notify_from_anywhere`

```rust
pub fn notify_from_anywhere(self, bits: u32)
```

Like `notify`, for code that does not know who calls it, such as the waker of
an async task. Works in a thread, also with interrupts masked, and in a handler.

### `ThreadId::priority`

```rust
pub fn priority(self) -> Option<Priority>
```

The priority in force now, with inheritance.

`None` if the thread has ended.

### `ThreadId::is_blocked`

```rust
pub fn is_blocked(self) -> bool
```

Whether the thread waits for something, instead of running or being ready to.

### `ThreadId::set_priority`

```rust
pub fn set_priority(self, _cx: &ThreadCx, priority: Priority)
```

Changes the priority that the thread asked for. If it now holds a mutex that a more urgent thread waits for, it still runs at the priority of that thread. Does nothing if the thread has ended.

## `info`

```rust
pub fn info(index: usize) -> Option<ThreadInfo>
```

Describes the thread in slot `index`, or `None` if the slot is free.

Slots go from 0 to `MAX_THREADS` - 1. It counts through the unused part of the stack, so it is for reports and not for work in a hurry.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/kernel/src/thread.rs#L393)

```rust
fn report(cx: ThreadCx) -> ! {
    loop {
        for index in 0..MAX_THREADS {
            if let Some(thread) = info(index) {
                println!("{}: {} of {} bytes", thread.name, thread.stack_used, thread.stack_size);
            }
        }
        cx.sleep(Duration::from_millis(10_000));
    }
}
```

## `ThreadInfo`

```rust
pub struct ThreadInfo {
    pub name: &'static str,
    pub priority: Priority,
    pub blocked: bool,
    pub stack_size: usize,
    /// The most stack this thread has ever used.
    pub stack_used: usize,
}
```

What a debugger or a report wants to know about a thread.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/kernel/src/thread.rs#L383)
