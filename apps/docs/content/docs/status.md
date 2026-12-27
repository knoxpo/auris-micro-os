---
description: Which parts are finished, on which branch they are, and what is still open.
branch: main
code: [docs/roadmap.md, docs/branches.md]
---

# Where the project stands

The checklist of all phases is the [roadmap](../../../../docs/roadmap.md). It ticks an item only when a test has shown it. This page is a summary from 27 December 2026.

| Phase | State | Where |
|---|---|---|
| M0 Facts | Done, 6 of 6 items | `main` |
| M1 Kernel | All 8 items done. One of three points to leave the phase is open | `main` |
| M2 Radio contract | 2 of 6 items done | `phase/2-radio-contract` |
| M3 Boards and SDK | 6 of 10 items done | `phase/3-boards-and-sdk`, and partly `main` |
| M4 to M10 | Not started | |

A page about something that is finished on a phase branch, but not in `main` yet, says so at its top.

## Still open in the kernel phase

The kernel tests pass on the computer and on the board. In the emulator, 12 tests are skipped that cannot work there, 6 of them in the kernel test itself. All 12 pass on the board.

The stress test found no fault in a run of 1,800 seconds. The 24-hour run that the roadmap asks for has not been done yet.

## What does not exist yet

- **Radio connections.** No phone can connect to a device with Auris.
- **Updates from a phone or a network.** Images are written over serial.
- **Drivers** for sensors, I2C and the ADC, as finished parts of Auris.
- **The second core.** Auris uses one core of the ESP32.
- **Releases.** Projects need a local copy of the repository.
- **Other computers.** The setup supports only Apple silicon Macs.
