---
description: The watchdog that resets a hanging chip, and when it runs.
branch: main
code:
  - ports/esp32/chip/src/watchdog.rs
  - ports/esp32/bootloader/src/main.rs
  - ports/esp32/start/src/lib.rs
  - ports/esp32/start/src/supervisor.rs
---

# Watchdog

A watchdog resets the chip unless the program shows in time that it still works. Auris uses the RTC watchdog, which resets the whole chip. This is what brings back the old version when a new one hangs.

```steps Which watchdog runs when
# The bootloader starts it | 9 seconds, to check and load the image and to hand over
# The start package starts it again | 10 seconds, for the trial
# * After 5 seconds, the trial ends | The program is confirmed and the watchdog stops
# After a panic it starts once more | 2 seconds, in case the message never gets out
```

```states The watchdog during the life of a program
# * Bootloader @ 0,0 | 9 seconds
- Trial: The start package takes over
- Reset: The bootloader hangs, or no program can start and no computer [sends one](../../../ota/recovery.md)
# Trial @ 1,0 | 10 seconds
- Off: The program has run for 5 seconds
- After a panic: The program panics
- Reset: The whole system hangs
# Off @ 2,0 | No watchdog runs
- After a panic: The program panics
# After a panic @ 2,1 | 2 seconds
- Reset: The message is out, or the time is over
# Reset @ 0,1 | The chip starts again
- Bootloader: The ROM loads it
```

After the trial, no watchdog runs in a program that uses the `auris` package. The profile `nano` has no trial, so there it stops as soon as the program starts.

With a [supervisor](../../../sdk/supervisor.md), it is different in every profile: the watchdog runs for good, with 3 seconds, and the supervisor feeds it at least once a second. `supervisor-test` shows it on the ESP32 in all four profiles.

## Functions

They are in `auris_chip_esp32::watchdog`:

| Function | What it does |
|---|---|
| `start(seconds)` | Resets the chip after this time. If it runs already, the new time counts from now |
| `feed()` | Starts the time anew |
| `stop()` | Turns it off |
| `reset()` | Resets the chip now |

The times are approximate. The watchdog counts with a slow clock of about 150 kHz, which differs from chip to chip.
