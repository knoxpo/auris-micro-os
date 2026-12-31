# Decorators and async tasks

A **decorator** is a line above a function that says what the function is for. It writes the code around it when the program is built, and adds nothing at run time.

| Above | Write | The function becomes |
|---|---|---|
| `fn` or `async fn` | `#[auris::main]` | The first thread of the program. There is one of these |
| `fn` | `#[auris::thread]` | One more thread |
| `async fn` | `#[auris::task]` | An async task, which runs inside a thread |
| `fn` | `#[auris::command]` | A command that somebody can run on the device |

[Hello, line by line](/docs/sdk/hello.md) explains the first one with pictures, and [the auris package](/docs/sdk/package.md#threads) has the rules for all threads.

## `#[auris::main]`

Makes a function the first thread of the program. Use it once.

It takes the settings of `thread`, and two for the whole program:

- `threads`, the other threads, by the names of their functions. The system starts all of them
  once the chip is ready. A thread that is not in this list does not run, and the compiler
  warns about it. A `Thread` that is made by hand has no such function, and needs `app!`.
- `supervisor`, a `Supervisor`. It resets the device if a thread does not check in before its
  limit, and lets a new version stay after an update only if it passes its self-test within 60
  seconds. Without one, nothing watches the program after the first 5 seconds.

```rust
use auris::{CheckIn, Duration, Supervisor, ThreadCx};

static ALIVE: CheckIn = CheckIn::new("sensor", Duration::from_millis(500));
static SUPERVISOR: Supervisor = Supervisor::new(&[&ALIVE]);

#[auris::main(priority = 7, stack = 4096, threads = [sensor], supervisor = SUPERVISOR)]
fn panel(cx: ThreadCx) -> ! {
    loop {
        cx.sleep(Duration::from_millis(5));
    }
}

#[auris::thread(priority = 5, stack = 2048)]
fn sensor(cx: ThreadCx) -> ! {
    loop {
        ALIVE.check_in(&cx);
        cx.sleep(Duration::from_millis(100));
    }
}
```

With the feature `async`, main can be an `async fn` that takes a `Spawner`. `auris::task` shows one.

The decorators use `app!`, so a program has either this or `app!`.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/lib.rs#L145)

[The supervisor](/docs/sdk/supervisor.md) says what it notices, and how to write a self-test.

## `#[auris::thread]`

Makes a function a thread, with the name of the function. It runs if `main` lists it.

Both settings have to be there:

- `priority`, from 1 to 31. The most urgent thread has the highest.
- `stack`, in bytes, a multiple of 16 and at least 1024.

Each takes a number or a constant. The function takes a `ThreadCx` and never returns, but can
end with `cx.exit()`. `app!` takes the thread too, as `sensor::THREAD` for a function `sensor`.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/lib.rs#L186)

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

What follows needs the feature `async` of the package `auris`. [Async tasks](/docs/kernel/async-tasks.md) explains when to use them.

## `#[auris::task]`

Makes an `async fn` a task, which an async `main` or `run_tasks` spawns. Needs the feature `async`.

```rust
use auris::{Spawner, embassy_time::Timer};

#[auris::main(priority = 10, stack = 16384)]
async fn lamp(spawner: Spawner) {
    spawner.spawn(blink().unwrap());
}

#[auris::task]
async fn blink() {
    loop {
        Timer::after_millis(500).await;
    }
}
```

Tasks run inside a thread, and share its stack. While none of them has anything to do, the thread
sleeps. An async main is the first task of its thread. It may return, and the others go on.

**A task must not block**, or all tasks of its thread wait too. So it gets no `ThreadCx`. A program
that needs one first has a plain main that ends with `run_tasks`.

This is the decorator of Embassy's executor, and takes the same settings. With
`#[auris::task(pool_size = 2)]`, two of the task can run at once.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/lib.rs#L176)

## `Spawner`

Starts async tasks. An async `main` gets one. Needs the feature `async`.

`spawner.spawn(blink().unwrap())` starts the task `blink`. `unwrap` panics if as many of it as `pool_size` run already.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/lib.rs#L192)

## `run_tasks`

```rust
pub fn run_tasks(cx: &ThreadCx, init: impl FnOnce(Spawner)) -> !
```

Runs async tasks in this thread for good. The function that it takes spawns the first ones. Several
threads can each run tasks of their own. Needs the feature `async`.

```rust
use auris::{ThreadCx, embassy_time::Timer};

#[auris::main(priority = 10, stack = 16384)]
fn lamp(cx: ThreadCx) -> ! {
    // Calls that block go here.
    auris::run_tasks(&cx, |spawner| spawner.spawn(blink().unwrap()))
}

#[auris::task]
async fn blink() {
    loop {
        Timer::after_millis(500).await;
    }
}
```

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/lib.rs#L50)

## A command for the shell

[The shell](/docs/sdk/shell.md#a-command-of-your-own) shows how a command and an app fit into a program.

## `#[auris::command]`

Makes a function a command, which somebody can run on the device with `auris shell` or in a serial
terminal. Needs the feature `shell`, and a thread that calls `shell::over_cable`.

```rust
use core::{fmt::Write, sync::atomic::{AtomicU8, Ordering}};
use auris::{ThreadCx, shell::{self, Out}};

static LEVEL: AtomicU8 = AtomicU8::new(0);

/// Sets the brightness, 0 to 100.
#[auris::command]
fn level(_cx: &ThreadCx, out: &mut Out, percent: u8) -> shell::Result {
    if percent > 100 {
        return Err("0 to 100".into());
    }
    LEVEL.store(percent, Ordering::Relaxed);
    writeln!(out, "brightness is {percent}")?;
    Ok(())
}
```

- The name of the function is the name of the command.
- The comment above it is the help, up to the first empty line. It takes room in the program, and may
  have only ASCII characters. Name, arguments and help have at most 96 characters together.
- Behind `out` come the arguments: whole numbers such as `u8` and `i32`, `bool`, which somebody types as
  `true` or `false`, and `&str`. Text with spaces stands in `"quotes"`, and text cannot have a quote in
  it. If one is missing, too much or does not fit its type, the command does not run.

It runs if `shell::commands!` or `shell::app!` lists it. The compiler warns about one that is in no list.

**It runs in the thread of the shell,** on its stack. It may block, and the shell waits for it as long as
it takes. It reaches another thread with a `Queue`, a `Mutex` or an atomic.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/lib.rs#L107)

## The packages of Embassy

`auris` passes on three packages of the [Embassy](https://embassy.dev) project, in the versions that were tested together. A program names them through `auris`, and needs no line for them in its `Cargo.toml`.

| Package | What is in it |
|---|---|
| `auris::embassy_time` | `Timer` and `Ticker` to wait in a task, and a `Duration` of its own, which is not that of `auris` |
| `auris::embassy_sync` | Channels, signals and mutexes between tasks |
| `auris::embassy_futures` | Waits for several things at once: `join` for all of them, `select` for the first |
