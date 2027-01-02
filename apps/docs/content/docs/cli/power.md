---
description: Ask a running device how it sleeps, how late its deadlines were, what keeps it awake, its time and its battery.
branch: main
code: [tools/cli/src/shell.rs, crates/shell/src/commands.rs, ports/esp32/start/src/shell/answers.rs, crates/shell/src/sleep.rs, crates/power/src/lib.rs, crates/auris/src/power.rs]
---

# auris inspect power

```bash
auris inspect power
```

Asks the program that runs on the board how it sleeps, and what keeps it awake. It does not restart the board, and changes nothing. The program needs [the shell](../sdk/shell.md). A [release](../sdk/shell.md#in-a-release) with a signed shell answers only the owner of a key, and `--key` names another file for it. This command does not set the clock of a release. [`auris time set`](time.md#a-release) does.

With [light sleep](../sdk/light-sleep.md):

```text
sleep      light, while all threads wait
slept      12 s of 15 s, 464 times
woken by   a pin 21 times, otherwise the time
deadlines  at most 0.000 ms late. It wakes 0.300 ms before them
awake for  calibration, 14 s of 120 s
awake for  command, 0 s of 30 s
awake for  cable, 0 s of 30 s
```

The numbers of this example are from the emulator, where nothing takes time to wake.

| Line | Means |
|---|---|
| `slept` | How long since the start, and how often |
| `woken by` | How many sleeps a pin ended. All others ended by a deadline, or after 10 seconds to count the clock |
| `deadlines` | The longest that a deadline had to wait for the chip to wake, and how early the chip wakes now |
| `awake for` | One line for each wake lock, with how long it is held and how long it should be at most. `TOO LONG` is behind one that passed that. `uart` and `pwm` are [drivers that light sleep would stop](../sdk/light-sleep.md#what-keeps-it-awake), and have no time. `edges` is a pin that watches for edges with [code of your own](../sdk/light-sleep.md#what-keeps-it-awake). `nothing` means that the device sleeps in its next pause |

**The question itself is something on the cable,** so it keeps the device awake for 30 seconds, and the line `cable` shows that. It is also a command of the shell, and the line `command` stands for itself.

A program that sleeps shows the last use too, and what is [set for sleep by itself](../sdk/sleep-schedules.md):

```text
by itself  light, after 10 s without use
last use   0 s ago, the cable
off        from 22:00 to 22:01, and sleeps deep then
wakes at   12:00
next       2026-12-29 22:00:00, to go off
```

The last use is a button with its GPIO, the cable, the program, a new time, or the start or a wake-up. `next` is in local time, and only for times of day.

With [deep sleep](../sdk/sleep.md), the first lines are these:

```text
sleep      deep, when the program asks for it, and wakes every 15 min 0 s
woken by   the time
```

A program without `[services.sleep]` answers that it never sleeps.

## The time of day

With [`[services.clock]`](../sdk/clock.md), there are these lines too, also in a program that never sleeps:

```text
time       2026-12-29 00:49:24 UTC, set by a computer 0 s ago, within 2 s
local      2026-12-29 01:49:24, UTC+01:00
last jump  from 2026-12-28 22:49:24 UTC to 2026-12-29 00:49:24 UTC, by a computer
```

`within` is how far off the time can be by now. `local` needs a time zone. The device gets the time of this computer when the command connects, before it answers.

## The battery

With [`[services.power]`](https://github.com/knoxpo/auris-micro-os/blob/main/docs/power.md) and `source = "battery"`, the last lines are these:

```text
battery    3912 mV, calibrated, 1 s ago
enough     yes
```

| Line | Means |
|---|---|
| `battery` | The last voltage that the program measured, and how long ago. Or `no voltage` with the reason, such as `TooLow` for a pin near 0 V |
| `enough` | What `board::enough_power()` answers the program now. After `no` comes the reason |

The question does not measure. So the lines are missing until the program has called `measure` for the first time, and always on mains. It is a voltage and not a percentage, because [the voltage alone does not tell](https://github.com/knoxpo/auris-micro-os/blob/main/docs/power.md#no-percentage) how full a battery is.

## No answer

In deep sleep and off, a device hears nothing. The command then says so and ends with exit code 3. Wake the device with its button or its reset pin, and ask again while it is awake. From light sleep, the question wakes it.

## Options

`--port` chooses the board, and `--json` prints the text in the field `output`. In any terminal with the shell, the command `power` prints the same.

It works in the emulator and on the ESP32. No real battery was connected yet.
