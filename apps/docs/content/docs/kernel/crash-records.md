---
description: What a panic, a stack overflow or a hang leaves behind, and how the next start keeps it.
branch: phase/4-ota-core
code: [crates/crash/src/lib.rs, ports/esp32/kernel/src/crash.rs, ports/esp32/start/src/lib.rs]
---

# Crash records

When a program crashes, the device resets and starts again. A crash record tells you afterwards what happened.

| Field | Holds |
|---|---|
| `kind` | `Panic`, `Watchdog` if the system hung, `Deadline` if a thread did not [check in](../sdk/supervisor.md), or `SelfTest` if a new version did not pass its self-test |
| `sequence` | The number of this record on the device |
| `uptime_us` | How long the program had run. After a hang, the last sign of life of the supervisor, or 0 without one |
| `thread` | The name of the thread, up to 16 bytes. For a self-test, the name of the check |
| `message` | File, line and text of the panic, up to 120 bytes |
| `address` | The instruction that failed, after a processor exception. If it used a memory address that is not allowed, that one is in the message |
| `build` | The first 8 bytes of the program's SHA-256, as [`auris build`](../cli/build.md) shows them |
| `stack` | The most that this thread ever used of its stack |
| `fullest` | The same for the thread that has the least room left |

A record holds no memory of the program, so no key gets there by itself. The text of a panic is yours, so do not put a key or user data in it.

After a hang, nobody could look at the stacks, so that record has neither them nor an address. Records of older versions of Auris stay readable, without the new fields.

Processor exceptions and overrun stacks end in a panic, so they leave a record too.

Only the first crash counts. The marks of the stacks come last, because they need the kernel's own data. If that is damaged, the record stays as it was and has no marks.

A panic before the program has looked at the last crash has no thread and no build ID, because the ones that are still there belong to the program before. A hang in that short time, right after the bootloader, still gets the thread and the build ID of the program before.

## Two steps

Writing flash while the system is failing is not safe. So a crash writes only to memory that survives a reset.

```steps From the crash to the record in flash
# The program crashes | All interrupts are masked, and a watchdog of 2 seconds starts
# * The record goes to RTC memory | This memory survives a reset, but not a power cut
# The reason is printed | On the serial port
# The chip resets | The bootloader starts a slot as usual
# The next start stores the record in flash | And prints it
```

A hang leads to a reset only while a [watchdog](../boards/espressif/esp32-devkit-v1/watchdog.md) runs. With the `auris` package, that is for the first five seconds, or all the time with a [supervisor](../sdk/supervisor.md). Nothing of the program could run any more then. The next start sees that the watchdog caused the reset and makes the record itself. The name of the running thread is still in RTC memory. The profile `nano` has no trial, so there the watchdog stops before the threads start, and a hang leaves no record unless the program has a supervisor.

```states Where a record is
# * No record @ 0,0 | The program runs
- In RTC memory: The program panics
- Watchdog reset: The whole system hangs while a watchdog runs
# In RTC memory @ 1,0 | It survives a reset, but not a power cut
- In flash: The next start stores it
- No record: The power goes first
# Watchdog reset @ 0,1 | Nobody could write a record, but the name of the thread is still there
- In flash: The next start makes the record and stores it
# In flash @ 1,1 | One of 16 sectors
- No record: 16 newer records have come, or an erase
```

## At the next start

A program with the `auris` package does this by itself, before its threads start. It prints a line such as:

```text
last crash: Panic in thread "pump": main.rs:42 the tank is empty
```

## In flash

On the ESP32, the records are in the 64 KiB from `0x1F0000`. There are 16 sectors with one record each, and the newest replaces the oldest. The profile `lite` has four sectors, at [another place](../boards/profiles.md#lite), and [`nano`](../boards/profiles.md#nano) has two.

Each record has a checksum. A power cut while one is stored can lose that record and the oldest ones, but never the newest one before it. A sector that does not keep the data is skipped.

[`auris inspect crashes`](../cli/crashes.md) shows them on the computer, and `auris::crash_record(&cx, 0)` returns the latest one to the program.

## What it costs

The records are in every program with the `auris` package. The address, the build ID, the marks of the stacks and the function that reads records made `hello` larger by 664 bytes of flash in `micro`, 588 in `lite` and 828 in `nano`, and by 64 bytes of data RAM.

`crash-test` and `supervisor-test` pass on the ESP32 in all four profiles, with [these results](../../../../../benchmarks/device-health-and-recovery-esp32.txt).
