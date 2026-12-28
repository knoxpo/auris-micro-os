# The auris package

`auris` is the only package that a program names. The chip is a feature of it:

```toml
[dependencies]
auris = { path = "<the repository>/crates/auris", features = ["esp32"] }
```

[`auris new`](/docs/cli/new.md) writes this line. Programs do not depend on how the port to a chip is made, so a new port will not change them.

## What is in it

[All names](/docs/sdk/reference.md) explains each of them, with its calls and examples.

| From `auris` | What it is |
|---|---|
| `app!` | Names the threads of the program |
| `println!` | Prints a line on the serial port |
| `Thread`, `Stack`, `Priority`, `ThreadCx`, `ThreadId` | [Threads](/docs/kernel/threads.md) |
| `Instant`, `Duration`, `Deadline`, `TimedOut` | [Time](/docs/kernel/time.md) |
| `Semaphore`, `Mutex`, `RecursiveMutex`, `Queue`, `EventFlags`, `Wait` | [Primitives](/docs/kernel/primitives.md) |
| `board!`, `wiring` | [The board module](/docs/sdk/board-module.md) and the types of its [devices](/docs/sdk/devices.md) |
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

Before your threads start, the system sets up the chip, stores the [record of the last crash](/docs/kernel/crash-records.md) and prints it. It also starts a thread of its own, `auris trial`. After five seconds, this thread [confirms a new version](/docs/ota/trial.md), stops the start-up watchdog and ends.

The package brings a panic handler too. See [what happens when a program fails](/docs/sdk/failures.md).

## What it does not have yet

The package gives programs no interrupt handlers of their own, no flash and no radio. For async tasks, add the package [`auris-async`](/docs/kernel/async-tasks.md) beside it. [Bluetooth](/docs/connect.md) works only in an example so far.

The package gives programs devices, and [no pins by their number](/docs/sdk/board-module.md#no-pins-by-number).
