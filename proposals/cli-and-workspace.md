# Proposal: command line and workspace

Status: agreed on 26 December 2026. `new`, `build`, `flash`, `monitor`, `doctor`, `setup`, `board check`,
`board init`, `inspect pins`, `inspect memory`, `inspect tasks` and `explain` work, for projects that use a local copy of
this repository. [Installing](../docs/install.md) says how releases are made.

## Decided

- A developer's project gets the operating system as a Git dependency on a release tag.
- The command line lives in this repository, in `tools/cli`.
- The only Espressif code in an image is the radio library (PRD 7.1). The build must refuse
  anything else.
- The word after `auris new` is the project's name. `auris new device` creates a folder called
  `device`, and any other name works too.
- Projects depend on one package, `auris`. It does not show the chip's code, so a change there
  does not change anyone's program. A program can run threads, print, and use what the
  [board file](../docs/board-files.md) names.
- The repository was private at first and became public on 26 December 2026. Its licence is
  the MPL 2.0 since 28 December 2026, and was MIT or Apache-2.0 before. [Licences](../LICENSING.md)
  has the details.
- Steps 1 to 3 below start now, beside the radio work. Steps 4 to 6 follow the go or no-go
  decision (0.6).

## Commands

```bash
auris new device --profile micro --target esp32-wroom-32
auris build
auris flash --monitor
```

In a terminal, `auris` alone shows a list of what makes sense in this folder, and `auris new` asks
for what is missing. [Below](#with-and-without-questions) is how that works.

## Profiles

A profile is a budget. The sizes are planned budgets for the whole flash, not measured sizes.

| ID | Planned total flash budget | |
|---|---|---|
| `nano` | 32-256 KiB | With 256 KiB, works on the ESP32 |
| `lite` | 512 KiB-1 MiB | Works on the ESP32 |
| `micro` | 2 MiB | First target |
| `micro-plus` | 4-16 MiB | |
| `edge` | 32 MiB or more | |

`new` shows the others as planned and refuses to create a project with them.

A budget may be smaller than the flash. The flash layout of `micro` ends at 2 MiB, although the test
board has 4 MB. `lite` has two layouts, for 1 MB and 512 KB. `flash_size` in `auris.toml` says which.
`nano` has one, for 256 KB.
`new --flash-size` writes it there, and without the option it takes the largest that the target has.
[Nano and Lite](nano-and-lite.md) has the addresses and the reasons.

## Target and board

`--target` names the module (`esp32-wroom-32`), while `boards/` names a circuit board
(`esp32-devkit-v1`). Both are right, because they are different things:

- A **target** is a chip or module: processor, memory, flash size, pins that exist, known
  faults, minimum chip revision.
- A **board** is the wiring around one target: which pin goes where, which USB adapter.

The rules:

1. `--target` always takes a target ID, never a board ID.
2. Every board file names its target, and does not repeat what the target file says.
3. `--board esp32-devkit-v1` is an optional shortcut. It selects the target as well. If both
   are given and disagree, that is an error.
4. With only `--target`, the project gets a board file of its own, without any wiring yet.

In this repository:

```
targets/esp32-wroom-32.toml           name, chip, minimum_revision, flash_size, crystal_mhz, cores, pins, buses
boards/esp32-devkit-v1/board.toml     name, target = "esp32-wroom-32", usb_serial
```

`new --board` puts a copy of the board file into the project.

## What `auris new` creates

| File | Holds |
|---|---|
| `Cargo.toml` | Name, version, release tag of the operating system, and the optimisation settings |
| `Cargo.lock` | The package versions that the release was tested with |
| `auris.toml` | Format version, profile, board, and the flash size if the profile has several |
| `boards/<name>.toml` | Target and wiring, in [this format](../docs/board-files.md) |
| `build.rs`, `.cargo/config.toml`, `rust-toolchain.toml` | Linker flags, chip and compiler |
| `src/main.rs` | A small program that prints a line every second |
| `.gitignore` | `/target` |

The settings have to be in the project, because Cargo does not take them from a dependency.
Each fact is stored once, so name and version leave the `[app]` table in PRD 8.1.

`src/main.rs` and `build.rs` come unchanged from one new example, `examples/esp32/hello`. The
four programs there now are chip tests, and never become templates. `scripts/check.sh` creates
a project and builds it, so the template cannot break unnoticed.

## With and without questions

- Everything that is asked can also be given as an option. After the questions of `new`, and after
  a choice in the list, the command that does the same without questions is shown.
- `new` asks for the name, the profile and the board. What is already there is checked before the
  first question. All five profiles are in the list, and choosing a planned one explains that it
  does not work yet and asks again.
- `flash` and `monitor` ask only if there are several adapters, or none. Then you can connect the
  board and let it look again. They ask before the build, and only look at names until then.
  `flash --dry-run` never asks.
- `setup` asks once, after it has shown everything.
- Nobody is asked with `--json`, `--no-input`, `AURIS_NO_INPUT` or `CI` (unless they are empty, `0`
  or `false`), with `TERM=dumb`, or if the input, the output or the error output is not a terminal. A missing
  answer then ends with exit code 2 and names the option.
- Ctrl-C or Esc in a question ends with exit code 130, and nothing has changed. Ctrl-C in
  `monitor` still ends with 0.
- Colours, boxes, steps and the spinner are only for a terminal. `NO_COLOR` turns the colours off.
  A pipe gets the plain text.
- A mistyped command, option, profile, target, board or shell gets a hint, such as "Did you mean
  build?". Nothing is guessed and run.
- `auris completion bash`, `zsh`, `fish` or `powershell` prints a script for the Tab key. It asks
  the command itself what fits, so it knows every option and the connected ports.
- Commands, options, help, hints and completion come from one table, `tools/cli/src/commands.rs`.

## The full screen of `monitor`

`auris monitor --screen`, or `auris flash --monitor --screen`:

```
hello, running for 26 s
hello, running for 27 s
E (27823) wifi: no answer from the router
hello, running for 28 s
 connected │ following │ 0:00:28 │ 32 lines │ /dev/cu.usbserial-1
q quit   ? keys   Space pause   / search   r restart   s save
```

- It has to be asked for. Without `--screen`, everything stays as it was: the output stays in the
  terminal after the end and can be selected there, and scripts see no difference. The list of
  `auris` alone offers both.
- With `--json`, `--no-input`, `AURIS_NO_INPUT`, `CI` or `TERM=dumb`, if the input, the output or the
  error output is not a terminal, or in a window with less than 40 columns or 8 rows, `--screen`
  gives the plain output. It says so on the error output, except with `--json`.
- It follows the newest line until somebody scrolls. A pause keeps the screen as it is, while the
  output is still collected. A search looks at finished lines, and ignores capital letters unless
  one is typed.
- If the adapter is gone, it waits and connects again by itself, without a restart of the board.
  Lines between `---` say when that happened. If it is still gone at the end, the exit code is 3, as
  without `--screen`. The other exit codes are the same too. It knows the adapter by the name of its
  port, so one that comes back with another name is not found.
- `s` writes everything that is still in memory to a new file `auris-monitor-1.log` in this folder.
  `--save` writes each line when it is complete, from the start. No file is ever replaced.
- It keeps up to 32 MiB of lines in memory, and then drops the oldest. A line over 16 KiB goes on in
  the next one.
- Nothing that the board sends reaches the terminal as it is. The 16 plain colours, bold and faint
  are read, and written again by the command. All other codes and control characters are dropped, and
  broken UTF-8 is shown as �. The plain output still passes everything on, as before.
- The terminal is given back after `q`, Ctrl-C, an error, a panic, SIGTERM, SIGHUP and SIGQUIT, and
  while Ctrl-Z stops the command. What the board sends meanwhile can get lost. Closing the window
  ends the command.
- `--save` tries to create its file before the port is opened and before `flash` writes anything.
- The keys are read by our own code on macOS and Linux, because the package crossterm waits for the
  rest of an unfinished key without a limit, and never ends when the terminal is closed. On Windows
  crossterm reads them. The drawing is our own. A library for whole screens would be more code than
  the few rows need.

## What `setup` installs

| Part | Where | Checked with |
|---|---|---|
| rustup, only if there is none | Cargo's folder | SHA-256 |
| Rust for this computer, only for a command built from source | rustup's folder | rustup |
| espup, only to install the compiler | `~/.auris/tools` | SHA-256 |
| Espressif's Rust compiler, linker and libclang, one folder for each version | `~/.auris/toolchains`, with a name in rustup | only HTTPS, by espup |
| espflash | `~/.auris/tools` | SHA-256 |

- `AURIS_HOME` names another folder than `~/.auris`. What is already in PATH in the right version
  is used, and not installed again.
- It first shows each part with version, size, address and folder. Without `--yes` and without a
  terminal it stops there, with exit code 2. `--dry-run` always stops there.
- It needs no password and changes no settings of a shell. On Windows, espup changes PATH,
  and `setup` puts it back.
- No toolchain that is there gets replaced. See [several versions side by side](toolchains.md).
- Apple's command line tools, a C compiler on Linux, or the build tools of Visual Studio have to be
  there already. If not, it names the command that installs them.
- A tool appears in its folder only when it is complete and its checksum was right, so it is safe to
  run it again after a problem. In the end it runs the checks of `doctor`.
- Espressif has no compiler for Intel Macs, and no tools are chosen yet for Windows on ARM.
- All versions and checksums are in `scripts/versions.env`. `scripts/setup.sh` gets rustup and Rust
  with everything for work on Auris itself, and then runs `auris setup --yes`.

## A release

`AURIS_RELEASE` in the environment of the build makes the command a release. Then `new` writes
`git = "https://github.com/knoxpo/auris-micro-os", tag = "v<version>"`, there is no question about a
copy, and `--os-path` and projects with a local copy are refused with the way to build them. A
command from any other build works only with the copy that it was built from. `auris --version` says
which of the two it is.

## How the commands behave

- **`build`** first checks the settings, the board file and the target, and shows warnings. With
  `--json` they are in `warnings` and `problems`. Then it compiles the program, and the bootloader from the same release. It then checks
  the images with the code that the bootloader itself uses. A program over the limit of
  the [profile](nano-and-lite.md#flash-layouts), 704 KiB for `micro`, or a full memory region fails with exit code 4. Every build has a [report](../docs/build-report.md).
  Espressif code outside the radio driver fails with exit code 1. The result is `target/auris/flash.bin`,
  flash up to the end of slot A. Compiler settings in the developer's environment reach the program,
  but not the bootloader.
- **`flash`** builds first. It writes slot A, then the bootloader and an empty slot choice, and
  restarts the board only at the end. The area for radio calibration and factory data stays, as long as the profile and its size stay.
  Nothing beyond the size of the profile is written.
  It uses espflash, and only version 4.7.0. Each write gets three tries. `--no-build` writes
  the last build, but refuses a damaged one, or one for another project version, profile,
  target or Auris release. It cannot see that source files or a local copy of Auris have
  changed. `--dry-run` shows what would be written and what stays, without opening the port.
  `--monitor` shows the output afterwards.
- **`monitor`** restarts the board and shows the output, with the fixes from
  `scripts/serial_log.py` for macOS. `--no-reset` leaves the program running, but still drops
  what arrives in the first 0.3 to 3 seconds. Ctrl-C ends it with exit code 0. With `--seconds`
  it stops after a time, and with `--until` at a text. It ends with exit code 1 if that text
  never came, also after Ctrl-C. `--save` also writes the output to a new file, as text without
  colours and control characters. `--screen` shows it on [a full screen](#the-full-screen-of-monitor).
- The port comes from `--port`, then `AURIS_PORT`, and otherwise it is the only USB serial
  adapter. In a script, several adapters end with exit code 2, because the command needs a choice.
  None, or
  a board that does not answer, ends with exit code 3. A port that another program uses is
  refused with exit code 1, and the message names the program.
- **`board check`** runs the checks of `tools/board`, as `build` does, but needs no compiler. With a
  file, it checks only that one, also outside a project. A file that this board file names, such as a
  calibration, is looked for in the folder of the project. A problem ends with exit code 1, and a warning
  with 0.
- **`board init`** writes `boards/<name>.toml` with the module and examples in comments, or with the
  wiring of a known board. It replaces no file, and leaves the choice in `auris.toml` alone. It asks for
  the name and the module. It does not ask for each device, because an option for every answer would be
  a second format for wiring.
- **`inspect pins`** joins the target file and the board file: who uses a pin, and what to know about a
  free one. It is refused if the board file has a problem.
- **`inspect memory`** and **`explain`** always build first, so that they never show an old program.
  They also work if the program is refused because of its size or its optional code, end with exit code
  0 then, and give the reason. If a memory region overflows there is no program, so they fail as `build`
  does. `explain` with a code such as HW-001 needs no project. An unknown name ends with exit code 2.
- **`doctor`** checks rustup, both compilers, the linker and espflash, with their exact
  versions, and the C linker of this computer. Inside a project it also checks the settings, whether Cargo can get the project's
  Auris, and whether this command belongs to it. Every problem comes with its fix, and what
  depends on it is skipped. It installs nothing and changes no file of the project, but Cargo
  may load missing packages into its own cache. What is in that cache already counts as
  reachable. It hides names, passwords and tokens in addresses. It has no time limit for a
  server that does not answer, but says that it is waiting for Cargo. It contacts a board only
  with `--port`, because that restarts the board. Then it checks chip, revision and flash size
  against the project's target, or `esp32-wroom-32` outside a project. `AURIS_PORT` is not
  enough. It ends with exit code 1 if a check failed, and 3 if the board does not answer.
- All of them have `--json` and the exit codes of PRD section 11. For `monitor`, that is one
  JSON object per line of output.
- The command line and the project must use the same release, by its tag. If not, it stops and
  prints the command that installs the right one, or the tag to set.
- Images contain no paths from the developer's computer.
- `new --os-path <folder>` uses a local copy of this repository. It is for people who work on
  Auris.

## Commands that wait

PRD section 11 also lists these for M1. Each needs something that is not there yet:

| Command | Why it waits |
|---|---|
| `test` | A project's program is for the chip and has no tests that run on a computer. Tests on the board need an agreed way to say which test runs and how it ended. Until then, `cargo test` works for logic in a package of its own, and `monitor --until` lets a script wait for a text of a test program. [Proposal](test-and-bench.md) |
| `bench` | The measurements are in `examples/esp32/benchmark` and measure the kernel, not a project. `scripts/benchmark.sh` runs them, stores them with the build ID, and takes the lock of the test board, which `auris` does not know. [Proposal](test-and-bench.md) |

`inspect tasks` waited too, and is built. It did not need the diagnostics of M4: it asks the
[shell](device-shell.md), whose `threads` command already had the names, priorities and stacks, so a
release is locked as for every command of it. The kernel counts processor time only for a program
with the feature `task-times`. [auris inspect tasks](../apps/docs/content/docs/cli/tasks.md) has
what the time includes.

## Order of work

Each step is a feature branch that merges into `phase/3-boards-and-sdk`.

| Step | Work | Needs |
|---|---|---|
| 1 | The `auris` package and the `hello` example | |
| 2 | `new`, with `targets/` and the smaller board file | 1 |
| 3 | `build` | 2 |
| 4 | `flash` and `monitor`, tested on the board | 3 |
| 5 | `doctor` | 3 |
| 6 | First release, `v0.1.0` | 4, 5, and roadmap items 0.3 and 1.0 |

The release waited for 0.3 and 1.0 because programs contained Espressif's `esp-hal` until then.
Now `build` refuses every Espressif package outside the radio driver, also in a project made with
`--os-path`, and also when Auris itself brings it.

The scripts stay until the command line gives the same results on the board. Removing one is a
separate decision.

## What was tried

Tried in copies, on a Mac: a project outside this repository, with the system as a Git
dependency on a local tag, builds together with its bootloader. The packer accepts the image.

Later, a project made by `new --os-path` ran on the ESP32, and so did the file that `build`
made for one. `scripts/project_test.sh` checks that this file equals what the scripts would
write for the same program.

On the ESP32, `flash` wrote such a project and it printed. Data at 0x12000 and 0x13000 stayed,
and so did an update in slot B, which no longer started. Writes that were stopped in the
middle left a board that did not start, once in the program and once in the bootloader. The
next `flash` repaired it each time. `monitor` and `scripts/serial_log.py` showed the same text in
20 starts each, every one right after a write, with no old output.

`doctor` passed with the real programs and the real board. With a rustup without toolchains, an
Auris folder that is gone, and a GitHub address that does not exist, it named the problem.

`board check`, `board init`, `inspect` and `explain` ran on a Mac, with the board file of the test bench,
and with programs that `build` refuses. For Linux and Windows they are only compiled.

The questions, the list, `setup` and completion were tried in pseudo terminals of several sizes,
with stand-ins for the board and for the programs that `setup` runs, on a Mac. Completion was tried
in Bash 3.2 and zsh. The files that `setup` downloads itself were downloaded, compared and started
once. A command built as a pretend release made a project and built it, with a tag in a local copy
in place of GitHub.

The full screen of `monitor` was tried in pseudo terminals on a Mac, with another one in place of the
board: the keys, a board that is unplugged and comes back, several sizes, every way to end it, a
closed window, and Ctrl-Z, `bg`, `fg` and `kill` in a shell. On the ESP32,
`flash --monitor --screen --save` wrote a program, showed it, restarted the board with `r`, searched,
paused, and saved the output. The key that saves and a real adapter that is unplugged were not tried
there.

A whole `setup`, `new`, `build` and `doctor` ran on temporary computers of GitHub: Linux on x64 and
arm64, and Windows on x64. On a Mac without the tools, `setup` and the build of this repository ran.

Not tried: completion in fish and PowerShell,
fetching Auris from GitHub, `doctor` with a board of an older revision or with less flash, pulling
the cable during a write, several boards at once, any board on Windows or Linux, and `flash`,
`monitor` and the questions on Windows. `scripts/check.sh` only compiles the command for those two. The
setup test, which is started by hand, runs it there.

## Later

For a flash size between two profiles, such as 384 KiB or 24 MiB,
suggest the largest profile that fits.
