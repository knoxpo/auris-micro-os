---
description: The one package that a program needs, what is in it, and what it does for you.
branch: main
code: [crates/auris/src/lib.rs, ports/esp32/start/src/lib.rs]
---

# The auris package

`auris` is the only package that a program names. The chip is a feature of it:

```toml
[dependencies]
auris = { git = "https://github.com/knoxpo/auris-micro-os", tag = "v0.1.0-preview.2", features = ["esp32"] }
```

From the version after 0.1.0-preview.2, its full name is `auris-os`, because `auris` belongs to somebody else on crates.io. The line then also needs `package = "auris-os"`. Programs still write `auris::`.

[`auris new`](../cli/new.md) writes this line. Programs do not depend on how the port to a chip is made, so a new port will not change them.

## What is in it

[All names](reference/index.md) explains each of them, with its calls and examples.

| From `auris` | What it is |
|---|---|
| `#[auris::main]`, `#[auris::thread]` | [Make a function a thread](#threads) |
| `#[auris::task]`, `Spawner`, `run_tasks` | [Async tasks](../kernel/async-tasks.md), with the feature `async` |
| `embassy_time`, `embassy_sync`, `embassy_futures` | Timers, channels and joins for async tasks, with the same feature |
| `app!` | [Names the threads](#app) of a program without `#[auris::main]` |
| `Supervisor`, `CheckIn` | The [supervisor](supervisor.md) of the threads, and the self-test after an update |
| `crash_record`, `CrashRecord` | Reads the [crash records](../kernel/crash-records.md) |
| `update` | [Signed updates over the cable](../ota/cable.md#add-it-to-a-program), with the feature `update` |
| `bluetooth` | [A Bluetooth device for phones](../connect/device.md), with the feature `bluetooth` |
| `connect` | [Messages between a device and an app](../../../../../docs/connect-messages.md#over-bluetooth), with the feature `connect`, and [pairing with the code on the label](../connect/pairing.md). [All names](reference/connect.md) |
| `shell` | [Commands on the running device](shell.md), in a release only for the owner of a key, with the feature `shell` |
| `sleep`, `#[auris::kept]` | [Light sleep](light-sleep.md) and wake locks, [deep sleep](sleep.md), [sleep by itself](sleep-schedules.md), and data that survives it, with `[services.sleep]` in `auris.toml` |
| `clock` | [The time of day](clock.md), set by whatever connects, and time zones, with `[services.clock]` in `auris.toml` |
| `power`, `board.power` | [The supply](power.md), with `[services.power]` in `auris.toml` |
| `log` | [Log messages](log.md) whose texts stay on the computer, with the feature `log` |
| `#[auris::command]` | [A command of your own](shell.md#a-command-of-your-own) for the shell, with the feature `shell` |
| `test`, `bench` | [Tests and measurements](reference/test.md) that `auris test` and `auris bench` run |
| `println!` | Prints a line on the serial port |
| `Thread`, `Stack`, `Priority`, `ThreadCx`, `ThreadId` | [Threads](../kernel/threads.md) |
| `Instant`, `Duration`, `Deadline`, `TimedOut` | [Time](../kernel/time.md) |
| `Semaphore`, `Mutex`, `RecursiveMutex`, `Queue`, `EventFlags`, `Wait` | [Primitives](../kernel/primitives.md) |
| `board!`, `wiring` | [The board module](board-module.md) and the types of its [devices](devices.md) |
| `device` | [One interface for each kind of device](../drivers/device-classes.md), such as a light |
| `embedded_hal` | The common traits for pins and buses, for drivers that you bring |
| `embedded_io` | The common traits for [serial lines](../drivers/serial-lines.md#with-other-packages) |
| `info`, `ThreadInfo` | What a thread is doing, and how much stack it has used |
| `spawn_raw`, `IsrCx`, `MAX_THREADS`, `MAX_APP_THREADS`, `SLICE` | For special cases |
| `Full`, `NoRoom`, `MutexGuard` | What some calls return |

## Features

A project names these in `Cargo.toml`, beside the chip:

| Feature | Brings |
|---|---|
| `panic-handler` | On by default. Without it, the program brings its own panic handler |
| `update` | [Signed updates over the cable](../ota/cable.md) |
| `shell` | [The shell](shell.md) |
| `task-times` | The shell, and the [processor time of each thread](../cli/tasks.md) |
| `log` | [Log messages](log.md) |
| `async` | [Async tasks](../kernel/async-tasks.md) |
| `bluetooth` | [A Bluetooth device for phones](../connect/device.md), with async tasks |
| `connect` | [Messages between a device and an app](../connect/pairing.md), with `bluetooth` |
| `simulated` | [Pretended devices](../drivers/testing/simulated.md), for tests on the computer only |

The clock, sleep and the flash layouts of Lite and Nano are features too. `auris build` turns them on from `auris.toml`, so a project does not name them.

## Threads

```rust
use auris::{Duration, ThreadCx};

#[auris::main(priority = 7, stack = 4096, threads = [sensor])]
fn panel(cx: ThreadCx) -> ! {
    loop {
        cx.sleep(Duration::from_millis(5));
    }
}

#[auris::thread(priority = 5, stack = 2048)]
fn sensor(cx: ThreadCx) -> ! {
    loop {
        cx.sleep(Duration::from_millis(100));
    }
}
```

- **`#[auris::main]` is there once.** Its function is the first thread, and `threads` lists the others by the names of their functions. A function `screen` in the module `display` is `display::screen`. The system starts all of them once the chip is ready.
- **A thread that is not in the list does not run.** The compiler warns that its function is never used, unless the function is `pub` in a package of its own.
- **`priority` and `stack` always have to be there.** Each takes a number or a constant, and [a wrong one](../kernel/threads.md) does not compile.
- **The name of the thread is the name of the function**, so also in crash records and in the build report.
- **There is room for 30 threads**, main included.
- `supervisor = ...` on main names the [supervisor](supervisor.md).

[Decorators and async tasks](reference/decorators.md) has each decorator with its details. They add nothing at run time. The program is the same to the byte as with the same statics written by hand.

If the program has no `#[auris::main]`, or two of them, only the linker notices, so `auris build` fails and `cargo check` does not. For two, it says that the symbol `AURIS_APP_SUPERVISOR` is already defined.

With the feature `async`, main can be [an `async fn`](../kernel/async-tasks.md).

## app!

The decorators use `app!`, and a program can use it itself, in place of `#[auris::main]`. This is for threads that are made in some other way, such as one with a name that is not that of its function:

```rust
static STACK: Stack<4096> = Stack::new();
static PUMP: Thread = Thread::new("pump 1", Priority::new(20), &STACK, pump);

auris::app!(PUMP, sensor::THREAD);
```

Use it once, outside any function. `sensor::THREAD` is the thread that `#[auris::thread]` makes of a function `sensor`.

## println!

It prints one line at 115200 baud, and returns when all of it is in the send buffer. That buffer holds 126 bytes, so a longer line waits until enough was sent. If several threads print at the same moment, their lines can mix.

## What it does by itself

Before your threads start, the system sets up the chip, stores the [record of the last crash](../kernel/crash-records.md) and prints it. It also starts a thread of its own, `auris trial`. After five seconds, this thread [confirms a new version](../ota/trial.md), stops the start-up watchdog and ends. With a [supervisor](supervisor.md), that takes its place and stays.

The package brings a panic handler too. See [what happens when a program fails](failures.md).

## What it does not have yet

The package gives programs no interrupt handlers of their own, and no access to flash besides its crash records and [updates](../ota/cable.md).

The package gives programs devices, and [no pins by their number](board-module.md#no-pins-by-number).
