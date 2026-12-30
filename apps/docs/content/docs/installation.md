---
description: Install the pinned compilers and tools on an Apple silicon Mac, and check that they work.
branch: main
code: [scripts/setup.sh, scripts/check.sh, scripts/env.sh]
---

# Installation

## What you need

- A Mac with Apple silicon. `scripts/setup.sh` stops on every other computer.
- Apple's command line tools. If they are missing, run `xcode-select --install`.
- To run programs on hardware: a board with an ESP32 of revision 3.0 or newer and 4 MB of flash, and a USB cable that carries data.

## Install the tools

```bash
git clone https://github.com/knoxpo/auris-micro-os.git
cd auris-micro-os
scripts/setup.sh
```

The script needs no Homebrew and no password, and is safe to run again. It downloads fixed versions, and checks the SHA-256 of each file that it fetches itself.

| Tool | Version | For |
|---|---|---|
| rustup | 1.29.4, only if you have none | Installs Rust |
| Rust | 1.100.1 | Tests and tools on your computer, and builds for RISC-V |
| Espressif's Rust compiler, with GCC 16.1.0_20260609 | 1.100.0.0 | Programs for the ESP32 |
| espup | 0.19.0 | Installs that compiler |
| espflash | 4.7.0 | Writes to the board |

On a clean Mac, this took 2 minutes in [the setup test](https://github.com/knoxpo/auris-micro-os/actions/runs/52058916533).

The tools go to `~/.cargo/bin`. If your shell does not find `cargo` afterwards, add that folder to its path:

```bash
export PATH="$HOME/.cargo/bin:$PATH"
```

## Check the result

```bash
scripts/check.sh
```

This runs the tests on your computer, builds for RISC-V and the ESP32, creates and builds a project outside the repository, compiles the `auris` command for Linux and Windows, and tests the install scripts. It never touches a board. It ends with one line for each part:

```text
ok    host
ok    riscv
ok    esp32
ok    project
ok    hosts
ok    installers
```

## Linux and Windows

`scripts/setup.sh` is only for the Mac. On Linux and on Windows x64, install Rust, build the [`auris` command](cli/index.md#build-it), and let [`auris setup`](cli/setup.md) install the rest. This works on GitHub's computers, but nobody has used a board there yet.

## The emulator, if you want it

Espressif's emulator can run the test programs without a board:

```bash
scripts/setup.sh emulator
```

It needs some libraries from Homebrew, and the script names those that are missing. A result from the emulator [never counts](contributing/scripts.md#in-the-emulator) as a result of the hardware.

## Next

Go on with the [quick start](quick-start.md). If something does not work later, [`auris doctor`](cli/doctor.md) says what is wrong and how to fix it.
