---
description: Ask a running device how it sleeps, how late its deadlines were, and what keeps it awake.
branch: phase/5-packages-and-power
code: [tools/cli/src/shell.rs, crates/shell/src/commands.rs, ports/esp32/start/src/shell.rs]
---

# auris inspect power

```bash
auris inspect power
```

Asks the program that runs on the board how it sleeps, and what keeps it awake. It does not restart the board, and changes nothing. The program needs [the shell](../sdk/shell.md), so this is for development.

With [light sleep](../sdk/light-sleep.md):

```text
sleep      light, while all threads wait
slept      12 s of 15 s, 464 times
woken by   a pin 21 times, otherwise the time
deadlines  at most 0.000 ms late. It wakes 0.300 ms before them
awake for  calibration, 14 s of 120 s
awake for  cable, 0 s of 30 s
```

The numbers of this example are from the emulator, where nothing takes time to wake.

| Line | Means |
|---|---|
| `slept` | How long since the start, and how often |
| `woken by` | How many sleeps a pin ended. All others ended by a deadline, or after 10 seconds to count the clock |
| `deadlines` | The longest that a deadline had to wait for the chip to wake, and how early the chip wakes now |
| `awake for` | One line for each wake lock, with how long it is held and how long it should be at most. `TOO LONG` is behind one that passed that. `nothing` means that the device sleeps in its next pause |

**The question itself is something on the cable,** so it keeps the device awake for 30 seconds, and the line `cable` shows that.

With [deep sleep](../sdk/sleep.md), the first lines are these:

```text
sleep      deep, when the program asks for it, and wakes every 15 min 0 s
woken by   the time
```

A program without `[services.sleep]` answers that it never sleeps.

## No answer

In deep sleep and off, a device hears nothing. The command then says so and ends with exit code 3. Wake the device with its button or its reset pin, and ask again while it is awake. From light sleep, the question wakes it.

## Options

`--port` chooses the board, and `--json` prints the text in the field `output`. In any terminal with the shell, the command `power` prints the same.

It does not show the battery, the last use or the time of day yet.

It works in the emulator. Nobody has run it with a real board yet.
