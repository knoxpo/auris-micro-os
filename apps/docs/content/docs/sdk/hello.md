---
description: The smallest complete program, line by line.
branch: main
code: [examples/esp32/hello/src/main.rs, examples/esp32/hello/build.rs, tools/cli/template/Cargo.toml.in]
---

# Hello, line by line

This is the program that `auris new` puts into a project. It prints a line every second.

```rust
#![no_std]
#![no_main]

use auris::{Duration, Priority, Stack, Thread, ThreadCx, println};

static STACK: Stack<4096> = Stack::new();
static HELLO: Thread = Thread::new("hello", Priority::new(5), &STACK, hello);

auris::app!(HELLO);

fn hello(cx: ThreadCx) -> ! {
    let mut next = cx.now();
    loop {
        println!("hello, running for {} s", next.as_micros() / 1_000_000);
        next += Duration::from_millis(1000);
        cx.sleep_until(next);
    }
}
```

- `#![no_std]` and `#![no_main]`: there is no operating system below the program, so Rust's standard library and its usual `main` do not exist here.
- `use auris::{...}` brings in the names that the program needs. The next sections explain each of them.
- `auris::app!` names the threads that the system starts.

::demo hello-parts Choose a name from the first line of the program to see where it is used and what it stands for.

## What is a duration?

A [`Duration`](../kernel/reference/time.md#duration) is a length of time, such as one second or 20 milliseconds. `Duration::from_millis(1000)` makes one.

`cx.now()` returns the other kind of time: an [`Instant`](../kernel/reference/time.md#instant), a point such as "12 seconds after the start". An instant plus a duration is a later instant. That is what `next += Duration::from_millis(1000)` does: it moves `next` one second on.

Why not just sleep for a second? Because printing takes time too, and that would be added to every round:

::demo steady-pace Change how long the work takes, and compare when the fifth round begins.

## What is a priority?

A [`Priority`](../kernel/reference/threads.md#priority) says how urgent a thread is, from 1 to 31. Of all threads that have work, the one with the highest number runs. When a more urgent one wakes up, it takes over at once.

`hello` has 5. It is the only thread of the program, so any number would do. The number starts to matter with the second thread: a pump that must stop in time gets a high one, and a log that can wait gets a low one. [Threads and the ready queue](../kernel/threads.md#which-thread-runs) lets you try it.

## What is a stack?

A [`Stack`](../kernel/reference/threads.md#stack) is the memory that a thread works in. Each function that it calls puts its variables there, and takes them away when it returns.

`Stack<4096>` sets aside 4,096 bytes. It is a `static`, so this happens when the program is built, and the build report counts it. Each thread needs a stack of its own, because each is in the middle of its own functions.

::demo stack-depth Call functions and return from them to see how the stack fills, and what happens when it is too small. The sizes of the calls are made up.

## What is a thread?

A [`Thread`](../kernel/reference/threads.md#thread) is a job that runs beside others, as if it had the processor to itself. `Thread::new` ties four things together:

| In the program | What it is |
|---|---|
| `"hello"` | Its name, for messages |
| `Priority::new(5)` | How urgent it is |
| `&STACK` | The memory that it works in |
| `hello` | The function that it runs |

That line only describes the thread. `auris::app!(HELLO)` is what makes the system start it. The function returns `!`, which means never: a thread does its work in a loop, and sleeps in between so that others can run.

## What is a thread context?

`cx` is a [`ThreadCx`](../kernel/reference/context.md#threadcx), the context of the thread. Think of a pass: whoever has it runs in a thread, and so may wait.

It matters because not all code may wait. An interrupt handler holds up the whole system while it runs. It gets no such pass, so a call that waits does not even compile there.

`hello` uses its pass twice: `cx.now()` reads the clock, and `cx.sleep_until(next)` lets others run until then. If you move work into a function of your own, hand it `&cx`.

## What is println!?

[`println!`](reference/macros.md#println) sends one line through the USB cable to your computer. `{}` is the place for a value: here `next` in whole seconds.

[All names](reference/index.md) has the same for everything else that a program can use.

## The build script

`build.rs` tells the linker to use the script that the `auris` package brings:

```rust
fn main() {
    println!("cargo:rustc-link-arg-bins=-nostartfiles");
    println!("cargo:rustc-link-arg-bins=-Tauris-kernel.x");
}
```

## Run it from the repository

The same program is the example `hello`. This builds it, writes it to the board and shows its output for 10 seconds:

```bash
scripts/run.sh hello 10
```

It overwrites the first 1 MiB of the flash.
