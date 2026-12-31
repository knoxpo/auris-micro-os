# Thread, Stack and Priority

A **thread** is a job that runs beside other jobs, as if it had the processor to itself. Each one needs two things of its own: a **stack**, which is the memory it works in, and a **priority**, which says how urgent it is.

What one thread is made of, from top to bottom:

- **Thread**: One static, made before the program starts
   - Name: For messages, such as the panic of a thread that has overrun its stack
   - Priority: 1 to 31. The most urgent thread that has work runs
   - Stack: The memory for its variables, and for the way back out of each function
   - Entry: The function that it runs. It gets a ThreadCx and never returns

```rust
#[auris::main(priority = 20, stack = 4096)]
fn pump(cx: ThreadCx) -> ! {
    loop {
        cx.sleep(Duration::from_millis(100));
    }
}
```

The decorator makes the `Stack`, the `Priority` and the `Thread`. So most programs never name these three types, and this is the same program with them:

```rust
static STACK: Stack<4096> = Stack::new();
static PUMP: Thread = Thread::new("pump", Priority::new(20), &STACK, pump);

auris::app!(PUMP);
```

[Threads and the ready queue](/docs/kernel/threads.md) explains how the kernel chooses between them.

## `Thread`

```rust
pub struct Thread { /* private */ }
```

A thread declared at build time.

It only describes the thread. A decorator such as `#[auris::thread]` makes it, or a program by hand. The thread starts when `#[auris::main]` or `app!` names it.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/kernel/src/thread.rs#L260)

### `Thread::new`

```rust
pub const fn new<const N: usize>(
    name: &'static str,
    priority: Priority,
    stack: &'static Stack<N>,
    entry: fn(ThreadCx) -> !,
) -> Self
```

`stack` must not be shared with another thread. `start` checks that.

`name` is for messages. `entry` is a function that never returns, so its type ends in `!`. If two threads share a stack, the start stops with a panic.

## `Stack`

```rust
pub struct Stack<const N: usize>(/* private */);
```

Memory for one thread's stack.

`N` is its size in bytes. When a function is called, its variables go onto the stack, and when it returns, they go away again. So a stack has to fit the deepest chain of calls.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/kernel/src/thread.rs#L244)

### `Stack::new`

```rust
pub const fn new() -> Self
```

`N` has to be a multiple of 16, and at least 1024. In a `static`, a wrong size does not compile.

Interactive on the website: Call functions and return from them to see how a stack fills, what stays as its highest mark, and what happens when it is too small. The sizes of the calls are made up.

To choose a size, start with 4096. Let the program do everything it can do, then read `stack_used` from `info`, and leave some room above that.

## `Priority`

```rust
pub struct Priority(/* private */);
```

How urgent a thread is: 1 to 31, and a higher number wins. 0 is kept for the idle thread.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/kernel/src/sched.rs#L35)

### `Priority::MAX`

```rust
pub const MAX: Priority = Priority(PRIORITIES as u8 - 1);
```

The most urgent priority, 31.

### `Priority::new`

```rust
pub const fn new(level: u8) -> Self
```

`level` is 1 to 31. In a `static` or a constant, another number does not compile. Anywhere else, it panics.

### `Priority::level`

```rust
pub const fn level(self) -> u8
```

The number from 1 to 31.

Interactive on the website: Wake threads and let them wait to see which one runs. A more urgent thread takes over at once, and threads of the same priority take turns.

A priority is not a share of the time. If a thread of priority 20 always has work, one of priority 10 never runs. So give a high number to work that is short and must not be late, and a low one to work that is long and can wait.

## `spawn_raw`

```rust
pub unsafe fn spawn_raw(
    name: &'static str,
    priority: Priority,
    stack: *mut u8,
    size: usize,
    entry: extern "C" fn(usize) -> !,
    arg: usize,
) -> Result<ThreadId, NoRoom>
```

Adds a thread from raw parts. It runs at once if it is more urgent than the caller,
which must be a thread or the boot code before `start`.

**Safety.** `stack` must be `size` bytes, aligned to 16, and belong to this thread until it ends.
`entry` must be sound to call with `arg`.

Most programs do not need it, because `#[auris::main]` starts their threads. In `entry`, `ThreadCx::new` makes the context.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/kernel/src/thread.rs#L342)

## `find`

```rust
pub fn find(threads: &[&Thread], index: usize) -> Option<ThreadId>
```

The thread with this number, as for `info`, if it is one of `threads`. So it is not one of the
kernel, nor one that `spawn_raw` made.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/kernel/src/thread.rs#L434)

## `is_alone`

```rust
pub fn is_alone() -> bool
```

Whether every other thread waits for something. The idle thread does not count. For a thread that wants to
send the chip to sleep, with interrupts masked until it does.

Only in `auris_kernel`, because the ports need it and programs do not.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/kernel/src/thread.rs#L446)

## `NoRoom`

```rust
pub struct NoRoom;
```

All thread slots are in use.

`spawn_raw` returns it. A place becomes free when a thread ends.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/kernel/src/thread.rs#L305)

## `MAX_THREADS`

```rust
pub const MAX_THREADS: usize = 32;
```

The most threads that can exist at a time, the idle thread included. A program can name `MAX_APP_THREADS` of them.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/kernel/src/sched.rs#L13)

## `SLICE`

```rust
pub const SLICE: Duration = Duration::from_millis(10);
```

How long threads of equal priority run before taking turns.

A thread that is alone at its priority has no such limit.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/kernel/src/sched.rs#L15)
