# Watchdog

> The code on this page is finished on the branch phase/4-ota-core, and is not in main yet.

A watchdog resets the chip unless the program shows in time that it still works. Auris uses the RTC watchdog, which resets the whole chip. This is what brings back the old version when a new one hangs.

Which watchdog runs when:

1. **The bootloader starts it**: 9 seconds, to check and load the image and to hand over
2. **The start package starts it again**: 10 seconds, for the trial
3. **After 5 seconds, the trial ends**: The program is confirmed and the watchdog stops
4. **After a panic it starts once more**: 2 seconds, in case the message never gets out

The watchdog during the life of a program:

- **Bootloader**: 9 seconds
   - to Trial: The start package takes over
   - to Reset: The bootloader hangs, or no program can start and no computer [sends one](/docs/ota/recovery.md)
- **Trial**: 10 seconds
   - to Off: The program has run for 5 seconds
   - to After a panic: The program panics
   - to Reset: The whole system hangs
- **Off**: No watchdog runs
   - to After a panic: The program panics
- **After a panic**: 2 seconds
   - to Reset: The message is out, or the time is over
- **Reset**: The chip starts again
   - to Bootloader: The ROM loads it

After the trial, no watchdog runs in a program that uses the `auris` package. The profile `nano` has no trial, so there it stops as soon as the program starts.

With a [supervisor](/docs/sdk/supervisor.md), it is different in every profile: the watchdog runs for good, with 3 seconds, and the supervisor feeds it at least once a second. `supervisor-test` shows it on the ESP32 in all four profiles.

## Functions

They are in `auris_chip_esp32::watchdog`:

| Function | What it does |
|---|---|
| `start(seconds)` | Resets the chip after this time |
| `feed()` | Starts the time anew |
| `stop()` | Turns it off |
| `reset()` | Resets the chip now |

The times are approximate. The watchdog counts with a slow clock of about 150 kHz, which differs from chip to chip.
