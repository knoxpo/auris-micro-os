---
description: Ask a running program which threads it has, how deep their stacks went, and how much processor time each had.
branch: phase/5-packages-and-power
code: [tools/cli/src/shell.rs, crates/shell/src/commands.rs, crates/kernel/src/times.rs, ports/esp32/start/src/shell/answers.rs]
---

# auris inspect tasks

```bash
auris inspect tasks
```

Asks the program that runs on the board for its threads. It does not restart the board, and changes nothing. The program needs [the shell](../sdk/shell.md). A [release](../sdk/shell.md#in-a-release) with a signed shell answers only the owner of a key, and `--key` names another file for it. A release without a shell answers nobody. It is the same as `auris shell threads`, and `--json` gives the text in `output`.

## Processor time

Counting it costs a little, so a program has to ask for it, in its `Cargo.toml`:

```toml
auris = { features = ["esp32", "task-times"] }  # beside what the line has already
```

`task-times` brings the shell with it. Without it, the program is the same to the byte as before, the command shows everything but the time, and says so.

```text
 #  NAME              PRIORITY  STATE    PROCESSOR TIME  MOST STACK USED
 1  idle                     0  ready           0.000 s      288 of 2,048
 2  text                     1  ready          32.780 s      416 of 4,096
 3  console                  2  running         0.003 s      2,208 of 6,144
since the start: 32.784 s
```

This example is from the emulator. The thread `text` of that program never sleeps, so `idle` had no time.

| Column | Means |
|---|---|
| `STATE` | `running` is the shell, which is answering. `ready` waits for its turn, `waiting` for time or an event |
| `PROCESSOR TIME` | How long the thread has run since the start |
| `MOST STACK USED` | The most that it has ever used, of its size |
| `since the start` | The time that they all share. After a restart or deep sleep, it begins again |

**What the time includes.** An interrupt handler counts to the thread that it stopped. The time of the idle thread includes what the chip [slept lightly](../sdk/light-sleep.md) by itself while all threads waited. The light sleep after the unused time or by a schedule is in no thread's time. A thread that has ended is not in the list, and its time is in no other line. The rows are not read at one instant, so they can differ by some milliseconds.

## Cost and how it was checked

In the program `shell-test` on the ESP32: about 850 bytes of flash, 532 of instruction memory and 512 of data memory, and a little time at each switch, which is not measured. It ran in the emulator and on the ESP32, with `scripts/shell_test.sh emulator tasks` and `board tasks`. With light sleep, `scripts/schedule_test.sh emulator` checks that a long sleep counts to no thread, with pretended sleep. That was not tried on a board.
