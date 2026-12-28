---
description: Which parts are finished, on which branch they are, and what is still open.
branch: main
code: [docs/roadmap.md, docs/branches.md]
---

# Where the project stands

The checklist of all phases is the [roadmap](../../../../docs/roadmap.md). It ticks an item only when a test has shown it. This page is a summary from 28 December 2026.

| Phase | State | Where |
|---|---|---|
| M0 Facts | Done, 6 of 6 items | `main` |
| M1 Kernel | All 8 items done. One of three points to leave the phase is open | `main` |
| M2 Radio contract | Done, 6 of 6 items | `main` |
| M3 Boards and SDK | 6 of 10 items done, the other 4 partly | `main` |
| M4 Auris OTA core | 4 of 12 items done, 6 partly | Not in `main` yet |
| Nano and Lite | 5 of 6 items done. Both run on the ESP32 | Not in `main` yet |
| M5 to M10 | Not started | |

A page about something that is finished on a phase branch, but not in `main` yet, says so at its top.

## Still open in the kernel phase

The kernel tests pass on the computer and on the board. In the emulator, 12 tests are skipped that cannot work there, 6 of them in the kernel test itself. All 12 pass on the board.

The stress test found no fault in a run of 1,800 seconds. The 24-hour run that the roadmap asks for has not been done yet.

## Done in the radio phase

An iPhone paired with the [`bluetooth` example](connect/first-connection.md) on the ESP32, and stayed connected for an hour. These parts are new:

- [Async tasks](kernel/async-tasks.md) in a kernel thread
- [The Bluetooth host](connect/host.md), and the package that connects it to a radio
- [The radio driver](connect/radio-copy.md) of the ESP32, with closed libraries from Espressif inside
- [Measured](connect/measured.md) size, memory and start time

## Still open in the boards phase

[Board files](boards/board-files.md), their [checks](boards/checks.md), the [board module](sdk/board-module.md) and the [build report](cli/build-report.md) are done. These are partly done:

| What | Works | Missing |
|---|---|---|
| I2C and the ADC | Tests on the computer, and on the ESP32 with nothing wired to it | A real I2C device, and known voltages to compare with |
| [Drivers](sdk/devices.md) for buttons, lights, a distance and a voltage | Tests with simulated parts, and on the ESP32 with nothing connected | Any real part |
| The [test bench](../../../../docs/bench.md) with seven devices | The program starts, and names each part as missing | The bench itself |
| The [`auris` command](cli/index.md) | All commands on these pages | A normal release |

## What does not exist yet

- **Bluetooth in the `auris` package.** Only [an example](connect/first-connection.md) can connect to a phone. It stores no keys, and anyone near can pair with it.
- **Updates from a phone or a network.** Images are written over serial. Signed updates by cable passed on the ESP32, and are not in `main` yet.
- **The second core.** Auris uses one core of the ESP32.
- **A normal release.** Previews are on the [releases page](https://github.com/knoxpo/auris-micro-os/releases). If it is empty, projects need a local copy of the repository.

## Computers

macOS on Apple silicon is the only system where everything was tried. On Linux and on Windows x64, `auris setup`, `new`, `build` and `doctor` work on GitHub's computers. Nobody has used a board there yet. On Windows, `flash`, `monitor` and the questions have not been tried at all.
