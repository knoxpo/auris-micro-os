---
description: What the auris command does, how to build it, and what all its commands share.
branch: main
code: [tools/cli/src/main.rs, tools/cli/src/output.rs, tools/cli/src/port.rs]
---

# The auris command

`auris` creates projects, builds them, writes them to a board and shows their output. It runs on your computer and reaches a board only through a serial port.

| Command | What it does |
|---|---|
| [`auris new`](new.md) | Creates a project |
| [`auris build`](build.md) | Compiles the program and its bootloader, and checks both |
| [`auris flash`](flash.md) | Builds, writes to the board and restarts it |
| [`auris monitor`](monitor.md) | Restarts the board and shows its output |
| [`auris doctor`](doctor.md) | Checks the tools, the project and, if you want, the board |

```states From an idea to a running board. Choose a state to see the commands
# * No project @ 0,0 | Only the tools are there
- Project: auris new creates it
# Project @ 1,0 | Source code, settings and a board file
- Built: auris build compiles and checks it
- On the board: auris flash builds first, then writes
# Built @ 2,0 | flash.bin is in target/auris
- On the board: auris flash --no-build writes it
- Project: You change the program
# On the board @ 2,1 | The program runs
- Output: auris monitor restarts the board
# Output @ 1,1 | You see what it prints
- Project: You change the program
```

## Try it here

This is the new, guided version of the command. It is on the branch `phase/3-boards-and-sdk`, and not in `main` yet. The rest of this page describes `main`.

- Start typing, and a list shows what fits. In a real shell, the Tab key brings it.
- Type `auris` alone to choose from a list.
- Type `auris new`, and it asks for whatever is missing.

::demo cli-emulator The auris command, emulated in the browser, with a board that is emulated too. Its help, completions and messages come from the real command. Write a program to the board, then make it panic or hang.

## Build it

There is no release yet, so build the command in a copy of the repository:

```bash
cargo build -p auris-cli
```

The result is `target/debug/auris`. After an update of the repository, build it again. These pages write `auris` for the full path.

`auris --help` lists all options.

## For scripts

With `--json`, every command prints its result as JSON and never asks a question. `monitor` prints one object for each line of output, and one at the end.

| Exit code | Meaning |
|---|---|
| 0 | Success |
| 1 | Failed |
| 2 | Wrong usage |
| 3 | The board was not found or does not answer |
| 4 | The program or the bootloader is too big for its place in flash |

## Which port

If exactly one USB serial adapter is connected, `auris` uses it. If there are several, choose one:

```bash
auris flash --port /dev/cu.usbserial-0001
```

The variable `AURIS_PORT` does the same for `flash` and `monitor`. `--port` wins over it. `doctor` contacts a board only with `--port`.

If another program has the port open, the command stops and names that program.
