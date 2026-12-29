---
description: The decorators main, thread, task and command, and what a program needs to run async tasks.
branch: phase/5-packages-and-power
code: [crates/auris/src/lib.rs, crates/macros/src/entry.rs, crates/macros/src/command.rs, crates/async/src/lib.rs]
---

# Decorators and async tasks

A **decorator** is a line above a function that says what the function is for. It writes the code around it when the program is built, and adds nothing at run time.

| Above | Write | The function becomes |
|---|---|---|
| `fn` or `async fn` | `#[auris::main]` | The first thread of the program. There is one of these |
| `fn` | `#[auris::thread]` | One more thread |
| `async fn` | `#[auris::task]` | An async task, which runs inside a thread |
| `fn` | `#[auris::command]` | A command that somebody can run on the device |

[Hello, line by line](../hello.md) explains the first one with pictures, and [the auris package](../package.md#threads) has the rules for all threads.

::api crates/auris/src/lib.rs main

[The supervisor](../supervisor.md) says what it notices, and how to write a self-test.

::api crates/auris/src/lib.rs thread

If the compiler warns that the function is never used, the `threads` of main do not list it:

```rust
#[auris::main(priority = 20, stack = 4096, threads = [screen])]
fn pump(cx: ThreadCx) -> ! {
    loop {
        cx.sleep(Duration::from_millis(100));
    }
}

#[auris::thread(priority = 5, stack = 2048)]
fn screen(cx: ThreadCx) -> ! {
    loop {
        cx.sleep(Duration::from_millis(500));
    }
}
```

## For async tasks

What follows needs the feature `async` of the package `auris`. [Async tasks](../../kernel/async-tasks.md) explains when to use them.

::api crates/auris/src/lib.rs task

::api crates/auris/src/lib.rs Spawner
- Spawner: `spawner.spawn(blink().unwrap())` starts the task `blink`. `unwrap` panics if as many of it as `pool_size` run already.

::api crates/auris/src/lib.rs run_tasks

## A command for the shell

[The shell](../shell.md#a-command-of-your-own) shows how a command and an app fit into a program.

::api crates/auris/src/lib.rs command

## The packages of Embassy

`auris` passes on three packages of the [Embassy](https://embassy.dev) project, in the versions that were tested together. A program names them through `auris`, and needs no line for them in its `Cargo.toml`.

| Package | What is in it |
|---|---|
| `auris::embassy_time` | `Timer` and `Ticker` to wait in a task, and a `Duration` of its own, which is not that of `auris` |
| `auris::embassy_sync` | Channels, signals and mutexes between tasks |
| `auris::embassy_futures` | Waits for several things at once: `join` for all of them, `select` for the first |
