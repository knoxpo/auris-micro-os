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
| `scripts/own_code.sh` | Checks that no ESP32 program holds an Espressif package, except the closed libraries in one with the [radio driver](../connect/radio-copy.md). Part of `check.sh` |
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
| `scripts/run.sh board-test 20 "board tests done"` | Tests the pins, bus and ADC of a [board module](../sdk/board-module.md), with nothing wired to the board |
| `scripts/run.sh onboard 120 "onboard: button ok"` | Tests the button and the light on the board. You press BOOT |
| `scripts/run.sh bench 120 "bench: ok"` | Runs the [test bench](../../../../../docs/bench.md), which needs its parts |
| `scripts/run.sh callback-test 30 "callback-test: ok"` | Tests what the radio driver does for the closed library |
| `scripts/run.sh async-test 60 "async-test: ok"` | Tests [async tasks](../kernel/async-tasks.md), and the Bluetooth host without the radio |
| `scripts/run.sh radio-start 60 "radio-start: ok"` | Starts the Bluetooth controller |
| `scripts/run.sh bluetooth 7200 "bluetooth: ok"` | A device for [a phone](../connect/first-connection.md). Ends after an hour of one connection |
| `scripts/benchmark.sh` | [Measures the kernel](../kernel/performance.md) and stores the result |
| `scripts/stress.sh minute` | Stresses the kernel for a minute, then makes faults on purpose to test the test |

The test commands fail if the board reports a failure. Some tests also erase flash above the first 1 MiB:

| Test | Erases |
|---|---|
| `kernel-test`, `bus-test` | 4 KiB at `0x1E0000` |
| `crash-test` | The crash records from `0x1F0000` |
| `chip-test` | The last 4 KiB, at `0x3FF000` |

A result of `stress.sh` is pass, fail or inconclusive. If the board lost power or its output did not reach the computer, the result is inconclusive, and the run has to be repeated.

## In the emulator

```bash
scripts/setup.sh emulator
scripts/emulator.sh kernel-test 60 "kernel tests done"
```

A test that cannot work there prints `skip` with the reason, and never counts as passed. A result from the emulator says nothing about the hardware.

## These pages

The documentation is in `apps/docs`. Its [README](../../../README.md) says how to run it and how to write a page.
