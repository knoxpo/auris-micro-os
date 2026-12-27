---
description: Compile the program and its bootloader, check both, and make one file for the flash.
branch: main
code:
  - tools/cli/src/build.rs
  - tools/cli/src/packages.rs
  - tools/cli/src/toolchain.rs
  - tools/pack/src/lib.rs
---

# auris build

```bash
auris build
```

Compiles the project in the current folder, or in the folder above it that holds `auris.toml`:

```text
Built device 0.1.0
  profile     micro
  target      esp32-wroom-32
  program     81 of 704 KiB
  bootloader  23 KiB
  for flash   target/auris/flash.bin
```

| Option | Meaning |
|---|---|
| `--locked` | Fails if `Cargo.lock` would change. For automatic builds |
| `--json` | Prints the result as JSON |

```steps What it does
# Reads the project | auris.toml, the board file and what Cargo knows
# Compiles the program | With the ESP32 compiler and linker, which it finds by itself
# Refuses Espressif packages | An Auris program holds none
# Compiles the bootloader | From the same copy of Auris
# Checks the sizes | 704 KiB for the program and 48 KiB for the bootloader
# * Writes flash.bin | The first 1 MiB of flash, checked with the bootloader's own code
```

## If the program is too big

The build ends with exit code 4 and says by how much. It leaves no `flash.bin`, so an older program cannot be taken for the new one.

This is about flash. If a program needs too much memory, the linker reports it, and the exit code is 1.

## The first build

Do the first build without `--locked`. It adds the project itself to `Cargo.lock` and drops the packages that it does not use. The versions stay the same. Later builds can use `--locked`.

## What is in the program

On the branch `phase/3-boards-and-sdk`, `auris build` also prints a [report](build-report.md) of what takes flash and memory.
