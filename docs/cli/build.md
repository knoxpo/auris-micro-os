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

The build ID is the start of the hash of the program. [Crash records](/docs/cli/crashes.md) hold it too, so you can tell which build crashed.

After this, it prints the [build report](/docs/cli/build-report.md): what takes flash and memory, and why it is there.

| Option | Meaning |
|---|---|
| `--locked` | Fails if `Cargo.lock` would change. For automatic builds |
| `--json` | Prints the result as JSON |

What it does:

1. **Reads the project**: auris.toml, the board file and what Cargo knows
2. **Compiles the program**: With the ESP32 compiler and linker, which it finds by itself
3. **Refuses Espressif packages**: Only the radio driver may bring one
4. **Checks the wiring**
   - [Board checks](/docs/boards/checks.md): A mistake in the board file stops the build.
5. **Compiles the bootloader**: From the same copy of Auris
6. **Checks the sizes and the content**
   - [Budgets](/docs/cli/build-report.md#budgets): The limits for flash and memory.
   - [Optional code](/docs/cli/optional-code.md): Code for the radio, the ADC, updates or the battery that nobody asked for.
7. **Writes flash.bin**: The start of flash with both, checked with the bootloader's own code

## If the program is too big

The build ends with exit code 4 and says by how much. It leaves no `flash.bin`, so an older program cannot be taken for the new one.

The same happens if it needs too much memory. The [budgets](/docs/cli/build-report.md#budgets) list all limits.

## The first build

Do the first build without `--locked`. It adds the project itself to `Cargo.lock` and drops the packages that it does not use. The versions stay the same. Later builds can use `--locked`.
