# Proposal: command line and workspace

Status: proposal. The `auris` command does not exist yet. Until it does, the scripts in
`scripts/` do its work.

## Decided

- A developer's project gets the operating system as a Git dependency on a release tag.
- The command line lives in this repository, in `tools/cli`.

## Commands

```bash
auris new device --profile micro --target esp32-wroom-32
auris build
```

`new` creates a project in the shape of the examples, so the examples keep the template
working. Without `--profile` it lists the five profiles to pick from. In a script, where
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

## Open

- Is `device` in `auris new device` the project's name, or a kind of project?
- Some sizes fall between two profiles, such as 384 KiB or 24 MiB. Suggestion: use the
  largest profile that fits.
