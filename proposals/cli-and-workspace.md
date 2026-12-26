# Proposal: command line and workspace

Status: agreed on 26 December 2026. `new`, `build`, `flash`, `monitor` and `doctor` work, for
projects made with `--os-path`. The first release is still to come.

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
- The repository was private at first and became public on 26 December 2026. It still needs a
  licence before a wider release.
- Steps 1 to 3 below start now, beside the radio work. Steps 4 to 6 follow the go or no-go
  decision (0.6).

## Commands

```bash
auris new device --profile micro --target esp32-wroom-32
auris build
auris flash --monitor
```

Without `--profile` it lists the five profiles to pick from. In a script, where
nobody can pick, it prints the list and ends with exit code 2 (wrong usage).

## Profiles

A profile is a budget. The sizes are planned budgets for the whole flash, not measured sizes.

| ID | Planned total flash budget | |
|---|---|---|
| `nano` | 32-256 KiB | |
| `lite` | 512 KiB-1 MiB | |
| `micro` | 2 MiB | First target |
| `micro-plus` | 4-16 MiB | |
| `edge` | 32 MiB or more | |

Until another profile works, `new` shows it as planned and refuses to create a project with it.

A budget may be smaller than the flash. The current flash layout ends at 2 MiB, so it fits
`micro`, although the test board has 4 MB.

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
| `auris.toml` | Format version, profile and board |
| `boards/<name>.toml` | Target and wiring, in [this format](../docs/board-files.md) |
| `build.rs`, `.cargo/config.toml`, `rust-toolchain.toml` | Linker flags, chip and compiler |
| `src/main.rs` | A small program that prints a line every second |
| `.gitignore` | `/target` |

The settings have to be in the project, because Cargo does not take them from a dependency.
Each fact is stored once, so name and version leave the `[app]` table in PRD 8.1.

`src/main.rs` and `build.rs` come unchanged from one new example, `examples/esp32/hello`. The
four programs there now are chip tests, and never become templates. `scripts/check.sh` creates
a project and builds it, so the template cannot break unnoticed.

## How the commands behave

- **`build`** first checks the settings, the board file and the target, and shows warnings. With
  `--json` they are in `warnings` and `problems`. Then it compiles the program, and the bootloader from the same release. It then checks
  the images with the code that the bootloader itself uses. An image over 704 KiB fails with
  exit code 4. One with more constant data than the chip can address, about 4 MiB, already
  fails in the linker, so it ends like any other compile error, with exit code 1. Espressif
  code outside the radio driver fails with exit code 1. The result is `target/auris/flash.bin`,
  the first 1 MiB of flash. Compiler settings in the developer's environment reach the program,
  but not the bootloader.
- **`flash`** builds first. It writes slot A, then the bootloader and an empty slot choice, and
  restarts the board only at the end. The area for radio calibration and factory data stays.
  It uses espflash, and only version 4.7.0. Each write gets three tries. `--no-build` writes
  the last build, but refuses a damaged one, or one for another project version, profile,
  target or Auris release. It cannot see that source files or a local copy of Auris have
  changed. `--dry-run` shows what would be written and what stays, without opening the port.
  `--monitor` shows the output afterwards.
- **`monitor`** restarts the board and shows the output, with the fixes from
  `scripts/serial_log.py` for macOS. `--no-reset` leaves the program running, but still drops
  what arrives in the first 0.3 to 3 seconds. Ctrl-C ends it with exit code 0. With `--seconds`
  it stops after a time, and with `--until` at a text. It ends with exit code 1 if that text
  never came, also after Ctrl-C.
- The port comes from `--port`, then `AURIS_PORT`, and otherwise it is the only USB serial
  adapter. Several adapters end with exit code 2, because the command needs a choice. None, or
  a board that does not answer, ends with exit code 3. A port that another program uses is
  refused with exit code 1, and the message names the program.
- **`doctor`** checks rustup, both compilers, the linker and espflash, with their exact
  versions. Inside a project it also checks the settings, whether Cargo can get the project's
  Auris, and whether this command belongs to it. Every problem comes with its fix, and what
  depends on it is skipped. It installs nothing and changes no file of the project, but Cargo
  may load missing packages into its own cache. What is in that cache already counts as
  reachable. It hides names, passwords and tokens in addresses. It has no time limit for a
  server that does not answer, but says that it is waiting for Cargo. It contacts a board only
  with `--port`, because that restarts the board. Then it checks chip, revision and flash size
  against the project's target, or `esp32-wroom-32` outside a project. `AURIS_PORT` is not
  enough. It ends with exit code 1 if a check failed, and 3 if the board does not answer.
- All of them have `--json` and the exit codes of PRD section 11. For `monitor`, that is one
  JSON object per line of output. Only `new` asks questions, and only in a terminal.
- The command line and the project must use the same release, by its tag. If not, it stops and
  prints the command that installs the right one, or the tag to set.
- Images contain no paths from the developer's computer.
- `new --os-path <folder>` uses a local copy of this repository. It is for people who work on
  Auris, and the only way until the first release.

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

Not tried: fetching Auris from GitHub, `doctor` with a board of an older revision or with less
flash, pulling the cable during a write, several boards at once, Linux and Windows.
`scripts/setup.sh` has not yet installed espflash on a computer without it.

## Later

When a second profile works: for a flash size between two profiles, such as 384 KiB or 24 MiB,
suggest the largest profile that fits.
