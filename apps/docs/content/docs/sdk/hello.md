---
description: The smallest complete program, line by line.
branch: phase/4-ota-core
code: [examples/esp32/hello/src/main.rs, examples/esp32/hello/build.rs, tools/cli/template/Cargo.toml.in]
---

# Hello, line by line

This is the program that `auris new` puts into a project. It prints a line every second.

```rust
#![no_std]
#![no_main]

use auris::{Duration, ThreadCx, println};

#[auris::main(priority = 5, stack = 4096)]
fn main(cx: ThreadCx) -> ! {
    let mut next = cx.now();
    loop {
        println!("hello, running for {} s", next.as_micros() / 1_000_000);
        next += Duration::from_millis(1000);
        cx.sleep_until(next);
    }
}
```

- `#![no_std]` and `#![no_main]`: there is no operating system below the program, so Rust's standard library and its usual `main` do not exist here.
- `#[auris::main]` makes the function below it the first thread of the program. The thread gets the name of the function, here `main`, for messages and crash records.
- `priority` is how urgent the thread is, [from 1 to 31](../kernel/threads.md#which-thread-runs).
- `stack` is the memory for the stack of the thread, 4096 bytes. It is a static, so the build knows about it.
- `main` gets a `ThreadCx`, which proves that it runs in a thread. It returns `!`, which means never.
- `next` is worked out before each sleep, so the lines come [at a steady pace](../kernel/time.md#sleep-at-a-steady-pace), however long printing takes.

## One more thread

Another thread is a function with `#[auris::thread]`, and main lists it:

```rust
#[auris::main(priority = 5, stack = 4096, threads = [sensor])]
fn main(cx: ThreadCx) -> ! { ... }

#[auris::thread(priority = 3, stack = 2048)]
fn sensor(cx: ThreadCx) -> ! { ... }
```

[The auris package](package.md#threads) says more about both.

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
