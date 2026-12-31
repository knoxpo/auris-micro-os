---
description: A new version gets one start. If it does not confirm itself, the last good one comes back.
branch: main
code:
  - crates/boot/src/lib.rs
  - crates/boot/src/record.rs
  - ports/esp32/start/src/lib.rs
---

# Trial, confirm and roll back

A new version could crash, hang or never start. So the bootloader starts it **once**. If the program does not confirm in that time that it works, the next start goes back to the last good version.

::demo boot-slots Write an update to the free slot, then let its trial succeed, let it hang, or damage it, and restart. The demo follows the rules of the real bootloader. On a device, an update over the cable writes the free slot.

```steps An update that works
# The new version is written to the free slot | Its record comes last, so a half-written slot never passes
# The slot is selected | The record of the old version stays
# The device restarts | The bootloader notes that the trial was used, and only then starts the new version
# * The new version runs for five seconds | The auris package does this by itself
# It confirms itself | From now on, this is the version to go back to
```

```states The life of a version. Choose a state to see what can happen next
# Written @ 0,0 | Complete, with its record
- Selected: The slot is selected for the next start
# * Selected @ 1,0 | It has its one trial left
- On trial: The device restarts
- Not started: The image is damaged
# On trial @ 2,0 | It runs, and the trial is used up
- Confirmed: It has run for five seconds
- Rejected: It panics, the whole system hangs, or the power goes
# Confirmed @ 2,1 | The version to go back to
# Rejected @ 1,1 | The other slot starts, and this version is not selected again by itself
# Not started @ 0,1 | The other slot starts
```

If the new version panics before that, or hangs so that the whole system stops, the chip resets. The bootloader sees a trial that was used and not confirmed, and starts the other slot. It also notes that the version failed, so that it is not tried again.

## Why a slot starts

| Reason | Meaning |
|---|---|
| `Confirmed` | The slot was selected and has confirmed that it works. After a failed update, this is the older version |
| `Trial` | The first start after an update |
| `Fallback` | Nothing usable was selected, so this is simply a slot with a good image |

After [`auris flash`](../cli/flash.md), nothing is selected. So the program starts as `Fallback`, without a trial.

If both slots were refused but one still holds a complete image, the bootloader starts that one. A refused version is better than a device that does nothing.

## When the power goes

The slot choice is in two sectors, used in turn. The sector of the version to go back to is not touched during an update. After the erase, each step only clears bits, so it never needs a second erase.

| The power goes | What the next start does |
|---|---|
| While the new version is written | Starts the old one. The new record is not there yet |
| While the slot is selected | Starts the old one, or the trial if the record is complete |
| During the trial | Goes back to the old one, because the trial is used up |
| After it confirmed itself | Starts the new one |

A test cuts the power at every write and erase, with four kinds of damage each time.

## What counts as working

With the `auris` package, a version confirms itself after it has run for five seconds. The trial notices a panic, and a hang that stops the whole system, for example with interrupts masked. It does not notice threads that loop or wait forever, even if all of them do.

A program with a [supervisor](../sdk/supervisor.md) decides more strictly: its threads have to check in, and its own checks have to pass, within 60 seconds. Otherwise the device goes back. A device on trial [does not go to deep sleep](../sdk/sleep.md#what-keeps-it-awake), because the wake-up would look like a failed start. `trial-test` shows it on the ESP32 in Micro and both sizes of Lite.
