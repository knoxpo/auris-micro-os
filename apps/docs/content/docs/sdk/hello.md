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
- `STACK` is the memory for the stack of the thread, 4096 bytes. It is a static, so the build knows about it.
- `HELLO` is the thread: its name for messages, its [priority](../kernel/threads.md#which-thread-runs), its stack and its function.
- `auris::app!` names the threads that the system starts.
- `hello` gets a `ThreadCx`, which proves that it runs in a thread. It returns `!`, which means never.
- `next` is worked out before each sleep, so the lines come [at a steady pace](../kernel/time.md#sleep-at-a-steady-pace), however long printing takes.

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
