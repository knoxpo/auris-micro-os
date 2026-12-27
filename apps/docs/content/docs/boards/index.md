---
description: The difference between a target, a board and a profile, and which ones exist.
branch: main
code:
  - targets/esp32-wroom-32.toml
  - boards/esp32-devkit-v1/board.toml
  - tools/cli/src/project.rs
---

# Targets and boards

Three things describe the hardware of a project:

| | What it is | Example |
|---|---|---|
| **Target** | A module: the chip and what is soldered to it | `esp32-wroom-32` |
| **Board** | The wiring around one target | `esp32-devkit-v1` |
| **Profile** | A budget for the whole flash | `micro` |

`auris.toml` in the project names the profile and the board file. The board file names the target:

```toml
schema = 1

[app]
profile = "micro"
board = "boards/device.toml"
```

An unknown or misspelled setting in `auris.toml` is an error.

## The target

`esp32-wroom-32` is the only target:

| | |
|---|---|
| Chip | ESP32, revision 3.0 or newer |
| Flash | 4 MB |
| Crystal | 40 MHz |
| Cores | 2, of which Auris uses one |

A program refuses to start on an older chip, and [`auris doctor --port`](../cli/doctor.md#check-a-board) checks the revision and the flash size of a connected board.

## The profile

`micro` is the only [profile](profiles.md) that works. `nano`, `lite`, `micro-plus` and `edge` are planned, and `auris new` refuses them. Their flash sizes are goals for a design, not measured sizes.

## Boards

There is one known board, the [ESP32 DevKit V1](espressif/esp32-devkit-v1/index.md). Without `--board`, `auris new` writes a board file with the name of the project and the target. In `main`, only the target in it is used. The wiring comes with the [board files](board-files.md) of phase 3.
