---
description: Reset the device when a thread that matters stops working, and test a new version before it stays.
branch: phase/4-ota-core
code:
  - crates/supervisor/src/lib.rs
  - ports/esp32/start/src/supervisor.rs
  - examples/esp32/supervisor-test/src/main.rs
  - examples/esp32/trial-test/src/main.rs
---

# The supervisor

A thread can stop doing its work while the rest goes on. The supervisor notices that. Each thread that matters checks in, and if one is late, the device leaves a [record](../kernel/crash-records.md) with its name and resets.

```rust
use auris::{CheckIn, Duration, Supervisor, ThreadCx};

static ALIVE: CheckIn = CheckIn::new("sensor", Duration::from_millis(500));
static SUPERVISOR: Supervisor = Supervisor::new(&[&ALIVE]).self_test(&[("sensor", sensor_works)]);

#[auris::main(priority = 5, stack = 4096, supervisor = SUPERVISOR)]
fn sensor(cx: ThreadCx) -> ! {
    loop {
        ALIVE.check_in(&cx);
        cx.sleep(Duration::from_millis(100));
    }
}

/// Runs only while a new version is on trial.
fn sensor_works() -> bool {
    true
}
```

A real check looks at something that the thread stored, as [below](#the-self-test-after-an-update).

A thread that main lists checks in the same way, with a `CheckIn` of its own.

Call `check_in` once in the loop of the thread, and never from another thread. The limit is 10 ms to one hour, counted from the start for the first time. Leave room for threads that are more urgent.

If anything in the program writes to flash, also settings or an update, stay well above 0.4 seconds. One erase can take that long, and no thread runs in that time. So a shorter limit can reset a device that works.

[Updates over the cable](../ota/cable.md) pause after each erase, also when they prepare the settings of a new device. A program that uses `auris-storage` itself has to take care of that: opening or cleaning up a store erases several sectors in a row, up to 16 on a new device. Give it a [`RegionFlash`](../kernel/flash-windows.md#write-from-a-thread) that sleeps after each one.

No thread is started again alone. Threads share memory, and nobody knows what the broken one left there.

## What it notices

| What happens | Who notices | What the record says |
|---|---|---|
| A thread waits forever or is stuck | The supervisor, within 100 ms after the limit | `Deadline`, with the name of that thread |
| An urgent thread loops, so others do not run | The same | `Deadline`, with the name of the thread that was late. The one that loops is not named |
| The kernel hangs, or a thread with interrupts masked | The hardware watchdog, after about 3 seconds | `Watchdog`, with the thread that ran last, and the last time when all was well |

The supervisor is the most urgent thread. It feeds the [hardware watchdog](../boards/espressif/esp32-devkit-v1/watchdog.md) at least once a second, and only while every thread is in time. A program with a thread that is as urgent, priority 31, and never waits also ends in a reset.

A check-in says that the thread goes around its loop. It does not say that the thread does the right thing.

## The self-test after an update

A new version is [on trial](../ota/trial.md) after an update. With a supervisor, it confirms itself only if, at the same moment:

- it has run for 5 seconds
- every thread has checked in, and none is late
- every check of `self_test` returns `true`

If that does not happen within 60 seconds, the device leaves a record with the name of the check and resets, and the bootloader goes back to the version before. A check has to answer at once, because the most urgent thread asks it every 100 ms. So let a thread do the work and store the result, and let the check read it. The checks run on the stack of the supervisor, and only about 1.6 KB of that is free.

If flash does not take the confirmation, the supervisor tries again until the 60 seconds are over. Then the record names `confirmation`. Only the tests on the computer cover that.

A device that is not on trial never runs the checks.

## Read the records

```rust
for record in (0..).map_while(|n| auris::crash_record(&cx, n)) {
    println!("{:?} in {}: {}", record.kind, record.thread.as_str(), record.message.as_str());
}
```

[`auris inspect crashes`](../cli/crashes.md) reads them from the computer.

## What it costs

Measured with `hello` and one thread that checks in:

| Profile | Flash | Data RAM | Instruction RAM |
|---|---|---|---|
| `micro`, `lite` | 216 bytes less | 1,048 bytes | 168 bytes |
| `nano` | 1,136 bytes | 3,100 bytes | 312 bytes |

In `micro` and `lite`, it takes the place of the thread that ends the trial, so only the difference counts. Its stack is 3 KiB. In the emulator, it used 1,472 bytes of that.

Without `supervisor =`, none of it is in the program.

In [Nano](../boards/profiles.md#nano), a program without a supervisor has no watchdog after the start, so a hang stays and leaves no record. With one, the watchdog stays on there too. Nano has no trial, so its self-test never runs.

## What is tested

Tests on the computer cover the rules, with a simulated clock. `supervisor-test` passes on the ESP32 in all four profiles, also the hang with masked interrupts, which the hardware watchdog ends. `trial-test` passes there in Micro and both sizes of Lite. [The results](../../../../../benchmarks/device-health-and-recovery-esp32.txt). The emulator has no such watchdog, so it skips that hang.

An [update over the cable](../ota/cable.md) reads and writes flash for a second at a time, and pauses so often that less urgent threads can still check in. A test on the computer shows this for a thread with a limit of one second, with erases of 0.4 seconds and a device whose settings were never prepared. `update-test` shows it in the emulator and on the ESP32 for a thread with a limit of two seconds, with [these results](../../../../../benchmarks/phase-4-together-esp32.txt).
