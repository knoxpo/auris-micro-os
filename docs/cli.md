# The auris command

`auris` creates projects, builds them, writes them to a board and shows their output. It runs on your computer and reaches a board only through a serial port.

| Command | What it does |
|---|---|
| [`auris setup`](/docs/cli/setup.md) | Installs the compiler and tools for the ESP32 |
| [`auris new`](/docs/cli/new.md) | Creates a project |
| [`auris build`](/docs/cli/build.md) | Compiles the program and its bootloader, and checks both |
| [`auris flash`](/docs/cli/flash.md) | Builds, writes to the board and restarts it |
| [`auris monitor`](/docs/cli/monitor.md) | Restarts the board and shows its output |
| [`auris test`](/docs/cli/test.md) | Runs the tests of the project on the board or in the emulator |
| [`auris bench`](/docs/cli/test.md#a-measurement) | Measures on the board, and stores the results |
| [`auris shell`](/docs/cli/shell.md) | Types commands to the program that runs on the board |
| [`auris ota`](/docs/cli/ota.md) | Makes a key, signs a release, and sends it to a device that runs |
| [`auris ota recover`](/docs/ota/recovery.md) | Sends a program to a bootloader that has none it can start |
| [`auris start-key`](/docs/ota/signed-start.md) | Makes the key for signed start |
| [`auris driver new`, `auris driver test`](/docs/cli/driver.md) | Starts a driver of your own from a template, and runs its tests |
| `auris board check`, `auris board init` | [Checks](/docs/boards/checks.md) a board file, and starts a new one |
| `auris inspect pins`, `auris inspect memory` | Shows the wiring of the project, and what takes its flash and memory |
| [`auris inspect crashes`](/docs/cli/crashes.md) | Reads the crash records from the board |
| [`auris inspect tasks`](/docs/cli/tasks.md) | Asks the running program for its threads, how deep their stacks went, and their processor time |
| [`auris inspect power`](/docs/cli/power.md) | Asks the running device how it sleeps, what keeps it awake, and its time |
| [`auris time set`](/docs/cli/time.md), [`auris time zone`](/docs/cli/time.md#auris-time-zone) | Gives the device the time of this computer, and finds the line of a time zone |
| `auris explain` | Explains the code of a check, or why something is in the program |
| [`auris add`](/docs/cli/add.md) | Adds a package to the project, after showing what it brings |
| [`auris publish`](/docs/cli/publish.md) | Puts a package into a private registry |
| [`auris doctor`](/docs/cli/doctor.md) | Checks the tools, the project and, if you want, the board |
| [`auris tools list`, `use`, `remove`](/docs/cli/tools.md) | Shows, chooses and removes versions of the compiler and espflash |
| `auris completion` | Prints the script for [the Tab key](#the-tab-key) |

From an idea to a running board. Choose a state to see the commands:

- **No project**: Only the tools are there
   - to Project: auris new creates it
- **Project**: Source code, settings and a board file
   - to Built: auris build compiles and checks it
   - to On the board: auris flash builds first, then writes
- **Built**: flash.bin is in target/auris
   - to On the board: auris flash --no-build writes it
   - to Project: You change the program
- **On the board**: The program runs
   - to Output: auris monitor restarts the board
- **Output**: You see what it prints
   - to Project: You change the program

## Try it here

- Start typing, and a list shows what fits. In a real shell, the Tab key brings it.
- Type `auris` alone to choose from a list of what you can do in this folder.
- Type `auris new`, and it asks for whatever is missing.

Interactive on the website: The auris command, emulated in the browser, with a board that is emulated too. Its help, completions and messages come from the real command. Write a program to the board, then make it panic or hang.

## Install it

[One line installs it](/docs/installation.md) on macOS, Linux and Windows. To work on Auris itself, [build it from the repository](/docs/contributing/setup.md#build-the-command).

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
| 4 | A [budget](/docs/cli/build-report.md#budgets) for flash or memory is exceeded |
| 130 | You cancelled a question |

`--locked` makes `build`, `flash`, `test`, `bench`, `explain`, `inspect memory`, `ota sign` and `ota recover` fail if `Cargo.lock` would change.

## Which port

If exactly one USB serial adapter is connected, `auris` uses it. If there are several, it asks. In a script, choose one:

```bash
auris flash --port /dev/cu.usbserial-0001
```

The variable `AURIS_PORT` does the same for `flash`, `monitor`, `shell`, `ota install` and `ota recover`. `--port` wins over it. `doctor` contacts a board only with `--port`.

If another program has the port open, the command stops and names that program.
