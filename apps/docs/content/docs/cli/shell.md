---
description: Type commands to the program that runs on the board.
branch: phase/5-packages-and-power
code:
  - tools/cli/src/shell.rs
  - tools/cli/src/shell/link.rs
  - tools/cli/src/shell/line.rs
  - tools/cli/tests/shell.rs
---

# auris shell

```bash
auris shell
```

Asks the program on the board while it runs: which threads there are, how deep their stacks went, what the last crashes left behind. It does not restart the board.

The program needs [a thread for the shell](../sdk/shell.md). It is for development, because whoever has the cable can use it.

It works in the emulator and [on the ESP32](../../../../../benchmarks/shell-esp32.txt). It compiles for Windows and Linux, and has not run there.

```
lamp 0.3.0, confirmed. Tab shows the commands, Ctrl-D ends
lamp> uptime
1 min 1 s
lamp> priority 1 5
panel has priority 5 until the next restart
```

If the program has [`[services.clock]`](../sdk/clock.md), the device also gets the time of this computer when you connect.

What the program prints appears above the line that you type, in a darker colour.

| Key | What it does |
|---|---|
| Up and Down | The lines from before. They are gone when you leave |
| Tab | Completes a command, or lists all that fit |
| Left, Right, Home, End, Backspace, Delete | Change the line |
| Ctrl-W, Ctrl-U, Ctrl-K | Delete the word before the cursor, everything before it, or everything after it |
| Ctrl-L | Clears the screen |
| Ctrl-C | Drops the line. While a command runs, it stops waiting for it |
| Ctrl-D | Ends, if the line is empty |

## In scripts

```bash
auris shell "priority 1 5"
```

Runs one command, and prints only its output. What the program prints meanwhile is left out. A command with several words needs quotes.

| Option | Meaning |
|---|---|
| `--port <PORT>` | The [serial port](index.md#which-port) of the board |
| `--json` | Prints the output in a JSON object. It needs a command |

| Exit code | Meaning |
|---|---|
| 0 | It worked |
| 1 | The device says no, such as `restart` while a version is on trial |
| 2 | There is no such command, or not with these arguments |
| 3 | No shell answers, or nobody knows if the command ran |
| 130 | Ctrl-C ended it before the command was sent. `auris shell` without a command also ends with this while it still looks for a shell |

If Ctrl-C comes after the command was sent, the code is 3, because it may have run.

A command in a script has at most 60 seconds, and may print at most 1 MiB. After that, `auris` stops waiting, shows what came, and ends with 3. The command may still run on the device. Without a script there is no such limit, and Ctrl-C stops the waiting.

## A command runs once

The cable can lose or damage bytes. `auris` asks again until it gets an answer, and the device runs the command only the first time.

- **If output got lost,** `auris` says how many bytes are missing. The command still ran.
- **If the device restarts before it answers,** nobody knows if the command ran. `auris` says so and does not try again. Look first, for example with `threads`.
- **If a command prints nothing new for about 15 seconds** and does not end, the same happens. No built-in command takes that long.

## If nothing answers

`auris` waits 8 seconds, and then says what it saw. After the first second it prints `Asking the device`, unless it runs a single command.

- **The program has no shell:** something was printed, but nothing answered. The program needs the feature `shell` and its thread. A more urgent thread that never rests also keeps the shell from answering.
- **Nothing is printed either:** check the power and the cable.

If a shell answers but does not name its commands, `auris` asks for them for 5 seconds at most, and says so. Everything works then, only Tab does not know them all. When another program or version starts on the device, `auris` asks for its commands after the next command that you run.

## A window that gets narrower

If you make the window narrower while a long line is at the bottom, a part of the old line can stay above the new one. Many terminals wrap old lines again, and `auris` cannot see that. No output is lost, and Ctrl-L clears the screen.

## What the device cannot do

Codes from the device that would move the cursor, clear the screen, rename the window or type something never reach your terminal. Only colours do.
