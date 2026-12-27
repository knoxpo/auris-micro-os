---
description: What a panic, a stack overflow or a hang leaves behind, and how the next start keeps it.
branch: main
code: [crates/crash/src/lib.rs, ports/esp32/kernel/src/crash.rs, ports/esp32/start/src/lib.rs]
---

# Crash records

When a program crashes, the device resets and starts again. A crash record tells you afterwards what happened.

| Field | Holds |
|---|---|
| `kind` | `Panic`, or `Watchdog` if the system hung |
| `sequence` | The number of this record on the device |
| `uptime_us` | How long the program had run. 0 after a hang, because nobody could write it down |
| `thread` | The name of the thread that was running, up to 16 bytes |
| `message` | File, line and text of the panic, up to 160 bytes |

Processor exceptions and overrun stacks end in a panic, so they leave a record too.

## Two steps

Writing flash while the system is failing is not safe. So a crash writes only to memory that survives a reset.

```steps From the crash to the record in flash
# The program crashes | All interrupts are masked, and a watchdog of 2 seconds starts
# * The record goes to RTC memory | This memory survives a reset, but not a power cut
# The reason is printed | On the serial port
# The chip resets | The bootloader starts a slot as usual
# The next start stores the record in flash | And prints it
```

A hang leads to a reset only while a [watchdog](../boards/espressif/esp32-devkit-v1/watchdog.md) runs. With the `auris` package, that is for the first five seconds. Nothing of the program could run any more then. The next start sees that the watchdog caused the reset and makes the record itself. The name of the running thread is still in RTC memory. The profile `nano` has no trial, so there the watchdog stops before the threads start, and a hang leaves no record.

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

No command reads the records from flash yet. The `crash-test` example does it with the packages of the port. A program with only `auris` has no access to flash.
