---
description: Install the auris command with one line, and let it get the compiler for your board.
branch: main
code: [scripts/install.sh, scripts/install.ps1, tools/cli/src/setup.rs, docs/install.md]
---

# Installation

You need no copy of the repository. One line installs the `auris` command, and the command gets everything else.

**The first preview is not out yet, so the lines of step 1 do not work today.** They will when it is on the [releases page](https://github.com/knoxpo/auris-micro-os/releases). Until then, [build the command yourself](contributing/setup.md).

## 1. Install the command

On a Mac with Apple silicon, and on Linux:

```bash
curl -fsSL https://github.com/knoxpo/auris-micro-os/releases/download/v0.1.0-preview.2/install.sh | sh
```

On Windows x64, in PowerShell:

```powershell
irm https://github.com/knoxpo/auris-micro-os/releases/download/v0.1.0-preview.2/install.ps1 | iex
```

Or with npm, on the same systems:

```bash
npm install -g @auris-os/auris@preview
```

The script needs no administrator rights. It compares the checksum of what it loads, and asks before it adds `auris` to the path of your shell. Then open a new terminal, and check:

```bash
auris --version
```

## 2. Get the tools for the ESP32

```bash
auris setup
```

This installs Rust if you have none, Espressif's compiler, and the program that writes to the board. It shows first what is missing, how big it is and where it comes from, and asks. [`auris setup`](cli/setup.md) has the details.

## 3. Check it

```bash
auris doctor
```

[`auris doctor`](cli/doctor.md) names what is still wrong, and how to fix it.

## The board

To run programs on hardware, you need a board with an ESP32 of revision 3.0 or newer and 4 MB of flash, such as the [ESP32 DevKit V1](boards/espressif/esp32-devkit-v1/index.md), and a USB cable that carries data.

## What works where

| Computer | |
|---|---|
| Mac with Apple silicon | Everything was tried here |
| Linux on x64 and arm64, Windows on x64 | Creating and building a project works on GitHub's computers. Nobody has used a board there yet |
| Mac with an Intel processor | Does not work, because Espressif has no compiler for it in this version |

## Update and uninstall

To update, run the line of the new version. [Installing the command](https://github.com/knoxpo/auris-micro-os/blob/main/docs/install.md) says how to uninstall it, which files it writes, and which options the script has.

## Next

Go on with the [quick start](quick-start.md).
