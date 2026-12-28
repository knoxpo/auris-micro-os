---
description: Compile the program and its bootloader, check both, and make one file for the flash.
branch: phase/5-packages-and-power
code:
  - tools/cli/src/build.rs
  - tools/cli/src/release_shell.rs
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
  bootloader  23 of 48 KiB
  build ID    15b24a11e030fa0b
  for flash   target/auris/flash.bin
```

The build ID is the start of the hash of the program. [Crash records](crashes.md) hold it too, so you can tell which build crashed.

After this, it prints the [build report](build-report.md): what takes flash and memory, and why it is there.

If the program has the [shell](../sdk/shell.md), a line `shell` says who can use it. A program with an open one is not signed for [signed start](../ota/signed-start.md), and a warning says so if there is a key for that.

| Option | Meaning |
|---|---|
| `--release` | Makes [a release](#a-release) |
| `--locked` | Fails if `Cargo.lock` would change. For automatic builds |
| `--json` | Prints the result as JSON |

```steps What it does
# Reads the project | auris.toml, the board file and what Cargo knows
# Compiles the program | With the ESP32 compiler and linker, which it finds by itself
# Refuses Espressif packages | Only the radio driver may bring one
# Checks the wiring
- [Board checks](../boards/checks.md): A mistake in the board file stops the build.
# Compiles the bootloader | From the same copy of Auris
# Checks the sizes and the content
- [Budgets](build-report.md#budgets): The limits for flash and memory.
- [Optional code](optional-code.md): Code for the radio, the ADC, updates or the battery that nobody asked for.
# * Writes flash.bin | The start of flash with both, checked with the bootloader's own code
```

## A release

```bash
auris build --release
```

A build without `--release` is for development. Today the two differ only if the program has the [shell](../sdk/shell.md), which is open in development. In a release it is left out, or it wants a signature. `[services.shell]` in `auris.toml` [says which](../sdk/shell.md#in-a-release). If it does not, `auris` asks, and writes the answer there. In a script it fails and names the lines to add.

At the end, `auris` looks into the finished program. If the shell in it is open after all, for example because a package starts one in its own way, the build fails.

`auris ota sign` always makes a release. So does `auris flash` for a board with signed start on.

## If the program is too big

The build ends with exit code 4 and says by how much. It leaves no `flash.bin`, so an older program cannot be taken for the new one.

The same happens if it needs too much memory. The [budgets](build-report.md#budgets) list all limits.

## The first build

Do the first build without `--locked`. It adds the project itself to `Cargo.lock` and drops the packages that it does not use. The versions stay the same. Later builds can use `--locked`.
