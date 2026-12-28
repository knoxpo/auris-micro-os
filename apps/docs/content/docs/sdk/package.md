---
description: The one package that a program needs, what is in it, and what it does for you.
branch: phase/4-ota-core
code: [crates/auris/src/lib.rs, ports/esp32/start/src/lib.rs]
---

# The auris package

`auris` is the only package that a program names. The chip is a feature of it:

```toml
[dependencies]
auris = { path = "<the repository>/crates/auris", features = ["esp32"] }
```

[`auris new`](../cli/new.md) writes this line. Programs do not depend on how the port to a chip is made, so a new port will not change them.

## What is in it

[All names](reference/index.md) explains each of them, with its calls and examples.

| From `auris` | What it is |
|---|---|
| `app!` | Names the threads of the program |
| `Supervisor`, `CheckIn` | The [supervisor](supervisor.md) of the threads, and the self-test after an update |
| `crash_record`, `CrashRecord` | Reads the [crash records](../kernel/crash-records.md) |
| `update` | [Signed updates over the cable](../ota/cable.md#add-it-to-a-program), with the feature `update` |
| `println!` | Prints a line on the serial port |
| `Thread`, `Stack`, `Priority`, `ThreadCx`, `ThreadId` | [Threads](../kernel/threads.md) |
| `Instant`, `Duration`, `Deadline`, `TimedOut` | [Time](../kernel/time.md) |
| `Semaphore`, `Mutex`, `RecursiveMutex`, `Queue`, `EventFlags`, `Wait` | [Primitives](../kernel/primitives.md) |
| `board!`, `wiring` | [The board module](board-module.md) and the types of its [devices](devices.md) |
| `embedded_hal` | The common traits for pins and buses, for drivers that you bring |
| `info`, `ThreadInfo` | What a thread is doing, and how much stack it has used |
| `spawn_raw`, `IsrCx`, `MAX_THREADS`, `MAX_APP_THREADS`, `SLICE` | For special cases |
| `Full`, `NoRoom`, `MutexGuard` | What some calls return |

## app!

```rust
auris::app!(PUMP, SENSOR, SCREEN);
```

Use it once, outside any function. It takes up to 30 threads, and the system starts all of them once the chip is ready.

## println!

It prints one line at 115200 baud, and returns when all of it is in the send buffer. That buffer holds 126 bytes, so a longer line waits until enough was sent. If several threads print at the same moment, their lines can mix.

## What it does by itself

Before your threads start, the system sets up the chip, stores the [record of the last crash](../kernel/crash-records.md) and prints it. It also starts a thread of its own, `auris trial`. After five seconds, this thread [confirms a new version](../ota/trial.md), stops the start-up watchdog and ends. With a [supervisor](supervisor.md), that takes its place and stays.

The package brings a panic handler too. See [what happens when a program fails](failures.md).

## What it does not have yet

The package gives programs no interrupt handlers of their own, no access to flash besides its crash records and [updates](../ota/cable.md), and no radio. For async tasks, add the package [`auris-async`](../kernel/async-tasks.md) beside it. [Bluetooth](../connect/index.md) works only in an example so far.

The package gives programs devices, and [no pins by their number](board-module.md#no-pins-by-number).
