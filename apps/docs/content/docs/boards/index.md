---
description: The difference between a target, a board and a profile, and which ones exist.
branch: main
code:
  - targets/esp32-wroom-32.toml
  - boards/esp32-devkit-v1/board.toml
  - boards/esp32-bench/board.toml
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

Three [profiles](profiles.md) work in the tools: `micro`, and `lite` and `nano`, which passed their tests on our board with 4 MB of flash. `micro-plus` and `edge` are planned, and `auris new` refuses them. Their flash sizes are goals for a design, not measured sizes.

## Boards

`auris new --board` knows two boards, both with the target `esp32-wroom-32`:

| Board | What it is |
|---|---|
| `esp32-devkit-v1` | The [ESP32 DevKit V1](espressif/esp32-devkit-v1/index.md), with no wiring yet |
| `esp32-bench` | The same board with [seven devices around it](../../../../../docs/bench.md), to test Auris. Nobody has built it with real parts yet |

Without `--board`, `auris new` writes a board file with the name of the project and the target. You add your own wiring to it, as [board files](board-files.md) shows.
