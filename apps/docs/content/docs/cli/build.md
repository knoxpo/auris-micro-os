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
  bootloader  23 of 48 KiB
  build ID    15b24a11e030fa0b
  for flash   target/auris/flash.bin
```

The build ID is the start of the hash of the program. [Crash records](crashes.md) hold it too, so you can tell which build crashed.

After this, it prints the [build report](build-report.md): what takes flash and memory, and why it is there.

If the program has the [shell](../sdk/shell.md), a line `shell` says that it is open to whoever has the cable. If the program is also signed for [signed start](../ota/signed-start.md), there is a warning.

If the program has [log messages](../sdk/log.md), a line `log texts` names the file with their texts. If only a text changes, that is another build with its own build ID and file. There is a warning if no thread sends them.

| Option | Meaning |
|---|---|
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

## If the program is too big

The build ends with exit code 4 and says by how much. It leaves no `flash.bin`, so an older program cannot be taken for the new one.

The same happens if it needs too much memory. The [budgets](build-report.md#budgets) list all limits.

## The first build

Do the first build without `--locked`. It adds the project itself to `Cargo.lock` and drops the packages that it does not use. The versions stay the same. Later builds can use `--locked`.
