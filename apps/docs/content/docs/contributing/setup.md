---
description: Set up a copy of the repository, build the auris command from it, and use it for a project.
branch: main
code: [scripts/setup.sh, scripts/check.sh, scripts/env.sh, tools/cli/src/new.rs]
---

# Work from the repository

This page is for work on Auris itself. To build a device with it, [install the command](../installation.md) instead.

## Set up the tools

You need a Mac with Apple silicon, because `scripts/setup.sh` stops on every other computer. If Apple's command line tools are missing, run `xcode-select --install`.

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

`scripts/setup.sh` is only for the Mac. On Linux and on Windows x64, install Rust, [build the command](#build-the-command), and let [`auris setup`](../cli/setup.md) install the rest. This works on GitHub's computers, but nobody has used a board there yet.

## Build the command

In the folder of the repository:

```bash
cargo build -p auris-cli
export PATH="$PWD/target/debug:$PATH"
```

The second line makes this terminal find it as `auris`. After an update of the repository, build it again.

A project that this command creates uses your copy of the repository, and not a release. In a terminal, `auris new` finds the copy by itself. In a script, `--os-path` has to name it, for `auris new` and for `auris driver new`:

```bash
auris new device --profile micro --board esp32-devkit-v1 --os-path ../auris-micro-os
```

The drivers in the repository are added from your copy too:

```bash
auris add auris-pwm-led --path ../auris-micro-os/drivers/pwm-led
```

## Run an example

This builds the example `hello`, writes it to the board and shows its output for 10 seconds. It overwrites the first 1 MiB of the flash:

```bash
scripts/run.sh hello 10
```

## The emulator, if you want it

Espressif's emulator can run the test programs without a board:

```bash
scripts/setup.sh emulator
```

It needs some libraries from Homebrew, and the script names those that are missing. A result from the emulator [never counts](scripts.md#in-the-emulator) as a result of the hardware.
