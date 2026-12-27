---
description: The scripts for checks, board tests, benchmarks and the emulator.
branch: main
code:
  - README.md
  - scripts/check.sh
  - scripts/run.sh
  - scripts/stress.sh
  - scripts/emulator.sh
---

# Scripts and tests

## Without a board

| Command | What it does |
|---|---|
| `scripts/setup.sh` | [Installs the tools](../installation.md) |
| `scripts/check.sh` | Tests on this computer, builds for every target, builds a new project, compiles the `auris` command for other systems, and tests the installers |
| `scripts/own_code.sh` | Checks that no ESP32 program holds an Espressif package. Part of `check.sh` |
| `scripts/emulator.sh <example> <seconds> [text]` | Runs an example in the emulator |

## On the board

These overwrite the first 1 MiB of the flash.

| Command | What it does |
|---|---|
| `scripts/run.sh hello 10` | Runs an example and shows its output for 10 seconds |
| `scripts/run.sh kernel-test 60 "kernel tests done"` | Tests the kernel |
| `scripts/run.sh chip-test 30 "chip tests done"` | Tests timers, interrupts and pins |
| `HOST=chip_test.py scripts/run.sh chip-test 120` | Also serial input, and the clock against your computer's |
| `scripts/run.sh bus-test 60 "bus tests done"` | Tests I2C and the ADC, with nothing wired to the board |
| `scripts/run.sh flash-test 180 "flash tests done"` | Tests the flash driver, and measures how long erasing and writing take |
| `scripts/run.sh ota-test 90 "ota tests done"` | Updates itself with a signed copy of its own image, and restarts five times |
| `scripts/run.sh board-test 20 "board tests done"` | Tests the pins, bus and ADC of a [board module](../sdk/board-module.md), with nothing wired to the board |
| `scripts/run.sh onboard 120 "onboard: button ok"` | Tests the button and the light on the board. You press BOOT |
| `scripts/run.sh bench 120 "bench: ok"` | Runs the [test bench](../../../../../docs/bench.md), which needs its parts |
| `scripts/benchmark.sh` | [Measures the kernel](../kernel/performance.md) and stores the result |
| `scripts/stress.sh minute` | Stresses the kernel for a minute, then makes faults on purpose to test the test |

The test commands fail if the board reports a failure. Some tests also erase flash above the first 1 MiB:

| Test | Erases |
|---|---|
| `storage-test` | The settings and pairing keys, 64 KiB from `0x1E0000` |
| `kernel-test`, `bus-test`, `chip-test` | 4 KiB at `0x019000`, which is reserved |
| `crash-test` | The crash records from `0x1F0000` |
| `flash-test` | All of slot B |
| `ota-test` | All of slot B. Below 1 MiB, it also writes slot A, the slot choice, the progress of updates and the reserved 4 KiB at `0x019000` |

`ota-test` leaves the board with slot B selected and confirmed. The next `run.sh` or `auris flash` starts from slot A again. After its end, it runs again only when it is written again.

`AURIS_PROFILE=lite-1m`, `lite-512k` or `nano` before a command uses the flash layout of [Lite](../boards/profiles.md#lite) or [Nano](../boards/profiles.md#nano), and nothing behind it:

```bash
AURIS_PROFILE=lite-512k scripts/run.sh kernel-test 60 "kernel tests done"
```

| What is different | Lite | Nano |
|---|---|---|
| The 4 KiB for `kernel-test`, `bus-test`, `chip-test` and `ota-test` | The first 4 KiB of the settings | The same |
| `flash-test` | As above | Erases the settings, and leaves out what needs more than two sectors |
| `storage-test` | As above | No pairing keys. It checks that they are refused |
| `ota-test` | As above | Does not build, because there is one slot |

A result of `stress.sh` is pass, fail or inconclusive. If the board lost power or its output did not reach the computer, the result is inconclusive, and the run has to be repeated.

## In the emulator

```bash
scripts/setup.sh emulator
scripts/emulator.sh kernel-test 60 "kernel tests done"
```

A test that cannot work there prints `skip` with the reason, and never counts as passed. The script also fails if a program writes behind the flash of its profile. A result from the emulator says nothing about the hardware.

## These pages

The documentation is in `apps/docs`. Its [README](../../../README.md) says how to run it and how to write a page.
