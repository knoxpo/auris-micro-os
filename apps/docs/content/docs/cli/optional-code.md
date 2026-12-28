---
description: Why a build fails when code for the radio, the ADC, updates or the battery comes in unasked.
branch: main
code:
  - docs/build-report.md
  - tools/cli/src/extras.rs
  - scripts/buttons_only.py
  - examples/esp32/buttons/src/main.rs
---

# Optional code

A program holds code for four things only if the project asks for it: the **radio**, the **ADC**, **updates** and the **battery**. Otherwise `auris build` fails with exit code 1 and names the package.

## How a project asks

- **With a package** in its own `Cargo.toml`. If only another package brings it, that does not count.
- **With the feature `update`** of `auris` in its own `Cargo.toml`, for [updates over the cable](../ota/cable.md).
- **With the feature `bluetooth`** of `auris` in its own `Cargo.toml`, for the [radio](../connect/device.md).
- **With an analog device** in the board file, for the ADC.

## How the build finds such code

It looks for words in the names of all packages. Inside Auris, it also looks at the names of source files and modules. Digits do not matter, so `adc1` counts as `adc`.

| For | Words |
|---|---|
| Radio | `radio`, `ble`, `bluetooth`, `wifi`, `hci`, `nimble`, `bluedroid` |
| ADC | `adc` |
| Update | `update`, `updates`, `updater`, `ota` |
| Battery | `battery`, `power`, `charger` |

The packages `trouble-host` and `esp-phy` count as radio too, by their full names.

A package counts as soon as it is compiled, even if the linker drops it. Only Auris's own [drivers](../boards/board-files.md#drivers) are compiled for every program, so they count when their code is in it.

## What it does not find

- Code whose name says nothing about what it does
- The project's own code, which is not checked

Every program can confirm itself to the bootloader after a trial, and store a crash record. That is not update code: it cannot receive or install anything.

## Proof

The `buttons` example is a program with two buttons. A test builds it as a project and compares every package and every Auris file in it with a list. None of the four is in it.

The ADC code of Auris is found too, in a project that has a voltage in its board file. So is the update code. That the build refuses the other two was tested with stand-in packages. The [radio driver](../connect/radio-copy.md) has a name that the check finds, and a project that names the driver itself builds. There is no real code for the battery yet.
