# Proposal: command line and workspace

Status: proposal. The `auris` command does not exist yet. Until it does, the scripts in
`scripts/` do its work.

## Decided

- A developer's project gets the operating system as a Git dependency on a release tag.
- The command line lives in this repository, in `tools/cli`.
- The only Espressif code in an image is the radio library (PRD 7.1). The build must refuse
  anything else.

## Commands

```bash
auris new device --profile micro --target esp32-wroom-32
auris build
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

For this repository, when the command line starts to read these files:

```
targets/esp32-wroom-32.toml           chip, minimum_revision, flash_size, crystal_mhz, cores
boards/esp32-devkit-v1/board.toml     name, target = "esp32-wroom-32", usb_serial
```

Today `board.toml` holds all of it, and nothing reads it yet.

## What `auris new` creates

| File | Holds |
|---|---|
| `Cargo.toml` | Name, version, release tag of the operating system, and the optimisation settings |
| `Cargo.lock` | The package versions that the release was tested with |
| `auris.toml` | Format version, profile and board |
| `boards/<name>.toml` | Target, and later the wiring |
| `build.rs`, `.cargo/config.toml`, `rust-toolchain.toml` | Linker flags, chip and compiler |
| `src/main.rs` | A small program that prints a line every second |
| `.gitignore` | `/target` |

The settings have to be in the project, because Cargo does not take them from a dependency.
Each fact is stored once, so name and version leave the `[app]` table in PRD 8.1.

`src/main.rs` and `build.rs` come unchanged from one new example, `examples/esp32/hello`. The
four programs there now are chip tests, and never become templates. `scripts/check.sh` creates
a project and builds it, so the template cannot break unnoticed.

## How the commands behave

- **`build`** compiles the program, and the bootloader from the same release. It then checks the
  images with the code that the bootloader itself uses. An image over 704 KiB fails with exit
  code 4, and Espressif code outside the radio driver fails with exit code 1.
- **`flash`** builds first. It writes slot A, then the bootloader and an empty slot choice, and
  restarts the board only at the end. The area for radio calibration and factory data stays.
- **`monitor`** shows the output, with the fixes from `scripts/serial_log.py` for macOS.
- **`doctor`** checks compilers, linker and access to the repository. It contacts a board only
  with `--port`, because that restarts the board.
- All of them have `--json` and the exit codes of PRD section 11. Only `new` asks questions,
  and only in a terminal.
- The command line and the project must use the same release. If not, it stops and prints the
  command that installs the right one.
- Images contain no paths from the developer's computer.
- `new --os-path <folder>` uses a local copy of this repository. It is for people who work on
  Auris, and the only way until the first release.

## Order of work

Each step is a feature branch that merges into `phase/3-boards-and-sdk`.

| Step | Work | Needs |
|---|---|---|
| 1 | The `hello` example, and the `auris` package if chosen below | |
| 2 | `new`, with `targets/` and the smaller board file | 1 |
| 3 | `build` | 2 |
| 4 | `flash` and `monitor`, tested on the board | 3 |
| 5 | `doctor` | 3 |
| 6 | First release, `v0.1.0` | 4, 5, and roadmap items 0.3 and 1.0 |

The release waits for 0.3 and 1.0 because programs contain Espressif's `esp-hal` until then.
Before that, `build` accepts `esp-hal` only in projects made with `--os-path`, and says so.

The scripts stay until the command line gives the same results on the board. Removing one is a
separate decision.

## What was tried

Tried in copies, on a Mac: a project outside this repository, with the system as a Git
dependency on a local tag, builds together with its bootloader. The packer accepts the image.

Not tried: such a project on a board, fetching from GitHub, writing flash in two steps on a
board, Linux and Windows. The command line itself does not exist yet.

## Open

1. **Is `device` in `auris new device` the project's name?** Suggestion: yes. It creates a
   folder called `device`, and any other name works too.
2. **One package named `auris` for projects to depend on?** Suggestion: yes, without showing
   `esp-hal`. Replacing `esp-hal` then does not change anyone's program. Until our own pin code
   exists, a program can run threads and print, but not use pins.
3. **Who can use it, and when?** The repository is private and has no licence. Suggestion: give
   a few testers read access. Choose a licence and make it public before a wider release.
4. **Start now, or after the go or no-go decision (0.6)?** Suggestion: steps 1 to 3 now, beside
   the radio work, because they hardly need the board. Steps 4 to 6 after 0.6.

Later, when a second profile works: for a flash size between two profiles, such as 384 KiB or
24 MiB, suggest the largest profile that fits.
