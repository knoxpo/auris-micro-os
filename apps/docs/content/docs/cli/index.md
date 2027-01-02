---
description: What the auris command does, how to build it, and what all its commands share.
branch: main
code: [tools/cli/src/main.rs, tools/cli/src/output.rs, tools/cli/src/port.rs]
---

# The auris command

`auris` creates projects, builds them, writes them to a board and shows their output. It runs on your computer and reaches a board only through a serial port.

| Command | What it does |
|---|---|
| [`auris setup`](setup.md) | Installs the compiler and tools for the ESP32 |
| [`auris new`](new.md) | Creates a project |
| [`auris build`](build.md) | Compiles the program and its bootloader, and checks both |
| [`auris flash`](flash.md) | Builds, writes to the board and restarts it |
| [`auris monitor`](monitor.md) | Restarts the board and shows its output |
| [`auris test`](test.md) | Runs the tests of the project on the board or in the emulator |
| [`auris bench`](test.md#a-measurement) | Measures on the board, and stores the results |
| [`auris shell`](shell.md) | Types commands to the program that runs on the board |
| [`auris ota`](ota.md) | Makes a key, signs a release, and sends it to a device that runs |
| [`auris ota recover`](../ota/recovery.md) | Sends a program to a bootloader that has none it can start |
| [`auris start-key`](../ota/signed-start.md) | Makes the key for signed start |
| [`auris provision`](provision.md) | Gives a device its identity and the code for its label |
| [`auris driver new`, `auris driver test`](driver.md) | Starts a driver of your own from a template, and runs its tests |
| `auris board check`, `auris board init` | [Checks](../boards/checks.md) a board file, and starts a new one |
| `auris inspect pins`, `auris inspect memory` | Shows the wiring of the project, and what takes its flash and memory |
| [`auris inspect crashes`](crashes.md) | Reads the crash records from the board |
| [`auris inspect tasks`](tasks.md) | Asks the running program for its threads, how deep their stacks went, and their processor time |
| [`auris inspect power`](power.md) | Asks the running device how it sleeps, what keeps it awake, and its time |
| [`auris time set`](time.md), [`auris time zone`](time.md#auris-time-zone) | Gives the device the time of this computer, and finds the line of a time zone |
| `auris explain` | Explains the code of a check, or why something is in the program |
| [`auris add`](add.md) | Adds a package to the project, after showing what it brings |
| [`auris publish`](publish.md) | Puts a package into a private registry |
| [`auris doctor`](doctor.md) | Checks the tools, the project and, if you want, the board |
| [`auris tools list`, `use`, `remove`](tools.md) | Shows, chooses and removes versions of the compiler and espflash |
| `auris completion` | Prints the script for [the Tab key](#the-tab-key) |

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

- Start typing, and a list shows what fits. In a real shell, the Tab key brings it.
- Type `auris` alone to choose from a list of what you can do in this folder.
- Type `auris new`, and it asks for whatever is missing.

::demo cli-emulator The auris command, emulated in the browser, with a board that is emulated too. Its help, completions and messages come from the real command. Write a program to the board, then make it panic or hang.

## Install it

[One line installs it](../installation.md) on macOS, Linux and Windows. To work on Auris itself, [build it from the repository](../contributing/setup.md#build-the-command).

`auris --help` lists the commands. `auris flash --help`, or `auris help flash`, explains one.

## The Tab key

`auris completion` prints a script that completes commands, options and ports. It works once `auris` is in your PATH. For zsh, add this line to `~/.zshrc`:

```bash
eval "$(auris completion zsh)"
```

It knows bash, fish and PowerShell too, and `auris completion --help` shows the line for each.

## For scripts

With `--json`, every command prints its result as JSON and never asks a question. `monitor` prints one object for each line of output, and one at the end.

These also stop all questions: `--no-input`, `AURIS_NO_INPUT=1`, `CI=1`, and output that goes to a file or a pipe. A missing answer then ends with exit code 2 and says what is missing.

| Exit code | Meaning |
|---|---|
| 0 | Success |
| 1 | Failed |
| 2 | Wrong usage, or an answer is missing |
| 3 | The board was not found or does not answer |
| 4 | A [budget](build-report.md#budgets) for flash or memory is exceeded |
| 130 | You cancelled a question |

`--locked` makes `build`, `flash`, `test`, `bench`, `explain`, `inspect memory`, `ota sign` and `ota recover` fail if `Cargo.lock` would change.

## Which port

If exactly one USB serial adapter is connected, `auris` uses it. If there are several, it asks. In a script, choose one:

```bash
auris flash --port /dev/cu.usbserial-0001
```

The variable `AURIS_PORT` does the same for `flash`, `monitor`, `shell`, `ota install` and `ota recover`. `--port` wins over it. `doctor` contacts a board only with `--port`.

If another program has the port open, the command stops and names that program.
