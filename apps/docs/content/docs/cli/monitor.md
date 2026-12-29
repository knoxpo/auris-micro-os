---
description: Restart the board and show what it prints.
branch: main
code: [tools/cli/src/monitor.rs, tools/cli/src/log.rs, tools/cli/src/full_screen.rs, tools/cli/src/full_screen/view.rs]
---

# auris monitor

```bash
auris monitor
```

Restarts the board and shows its output at 115200 baud, until you press Ctrl-C.

| Option | Meaning |
|---|---|
| `--port <PORT>` | The [serial port](index.md#which-port) of the board |
| `--screen` | Shows the output on a [full screen](#the-full-screen) |
| `--save <FILE>` | Writes the output to a new file too, without colours and control characters |
| `--no-reset` | Does not restart the board |
| `--seconds <N>` | Stops after this time |
| `--until <TEXT>` | Stops when the output contains this text |
| `--log-texts <PATH>` | The file or folder with the texts of [log messages](#log-messages) |
| `--json` | Prints one JSON object for each line, and one at the end |

If the device asks for [the time](../sdk/clock.md), it gets the one of this computer. That happens at each start of a program with `[services.clock]`. The question is not text, so it is not shown.

## The full screen

```bash
auris monitor --screen
```

It keeps the output, so that you can scroll back and search. If the adapter is unplugged, it waits and connects again.

| Key | What it does |
|---|---|
| Up and Down, PgUp and PgDn | Scroll by a line or a page |
| Home, End | Go to the oldest line, or follow the newest one |
| Space | Pauses. New lines are still collected |
| `/`, then `n` and `N` | Searches, then goes to the next or previous match |
| `r` | Restarts the board |
| `s` | Saves everything to a new file |
| `?` | Shows all keys |
| `q` or Ctrl-C | Quits |

It needs a terminal with at least 40 columns and 8 rows. Otherwise, you get plain output.

On the ESP32, restarting, searching, pausing and `--save` were tried. The key `s` and an adapter that is unplugged were tried only with a stand-in for the board.

## Log messages

Messages of [`auris::log`](../sdk/log.md) come as numbers. Their texts are in `target/auris/log` of the project, one file for each build. The command looks there by itself, from the current folder upwards, and in `CARGO_TARGET_DIR`. For another place, use `--log-texts`.

```text
    1.204117  warn   tank 2 is at 61 C  (src/main.rs:31)
--- 13 log messages were lost here ---
    1.310020  info   the pump starts  (src/main.rs:40)
```

First comes the time since the start in seconds. The second line shows where the buffer of the device was full, or where the cable lost something.

If there are no texts for the build on the board, one line says so, with the build ID. Then you get the numbers: `text 0x01a4: 2, 61`. The command never takes the texts of another build, because there the same number is another text. Keep the file with each release, because `cargo clean` removes it.

With `--json`, a message has a second field `log`, with its level, time, file and line. `--until` and `--save` see the finished message.

This was tried with the emulator and with stand-ins for a board, not on the ESP32.

## In scripts

With `--until`, the command fails if the text never comes. Together with `--seconds`, that makes a test. Without `--seconds`, it can wait forever.

```bash
auris monitor --seconds 10 --until "hello, running for 3 s"
```

## If nothing comes

The chip itself prints a few lines at every start. With `--seconds`, the command ends with exit code 3 if there was no output at all after a restart. Without it, the command waits until you press Ctrl-C. Check the power of the board and the cable.
