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

From the crash to the record in flash:

1. **The program crashes**: All interrupts are masked, and a watchdog of 2 seconds starts
2. **The record goes to RTC memory**: This memory survives a reset, but not a power cut
3. **The reason is printed**: On the serial port
4. **The chip resets**: The bootloader starts a slot as usual
5. **The next start stores the record in flash**: And prints it

A hang leads to a reset only while a [watchdog](/auris-micro-os/docs/boards/espressif/esp32-devkit-v1/watchdog.md) runs. With the `auris` package, that is for the first five seconds. Nothing of the program could run any more then. The next start sees that the watchdog caused the reset and makes the record itself. The name of the running thread is still in RTC memory.

Where a record is:

- **No record**: The program runs
   - to In RTC memory: The program panics
   - to Watchdog reset: The whole system hangs while a watchdog runs
- **In RTC memory**: It survives a reset, but not a power cut
   - to In flash: The next start stores it
   - to No record: The power goes first
- **Watchdog reset**: Nobody could write a record, but the name of the thread is still there
   - to In flash: The next start makes the record and stores it
- **In flash**: One of 16 sectors
   - to No record: 16 newer records have come, or an erase

## At the next start

A program with the `auris` package does this by itself, before its threads start. It prints a line such as:

```text
last crash: Panic in thread "pump": main.rs:42 the tank is empty
```

## In flash

On the ESP32, the records are in the 64 KiB from `0x1F0000`. There are 16 sectors with one record each, and the newest replaces the oldest.

Each record has a checksum. A power cut while one is stored can lose that record and the oldest ones, but never the newest one before it. A sector that does not keep the data is skipped.

No command reads the records from flash yet. The `crash-test` example does it with the packages of the port. A program with only `auris` has no access to flash.
