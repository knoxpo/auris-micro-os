---
description: Compile the program and its bootloader, check both, and make one file for the flash.
branch: phase/5-packages-and-power
code:
  - tools/cli/src/build.rs
  - tools/cli/src/sources.rs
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

| Option | Meaning |
|---|---|
| `--locked` | Fails if `Cargo.lock` would change. For automatic builds |
| `--json` | Prints the result as JSON |

```steps What it does
# Reads the project | auris.toml, the board file and what Cargo knows
# Checks the packages | Before Cargo compiles anything or runs a build script
- [Names and build scripts](#packages-that-it-refuses): Where a package comes from, and what it runs on your computer.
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

## Packages that it refuses

These stop the build with exit code 1, before anything is compiled and before a build script runs:

| Refused | Why |
|---|---|
| A package from crates.io, or from another registry, whose name has the prefix of your [private registry](publish.md) or is in it | It is somebody else's package. Perhaps `registry = "auris-private"` is missing in `Cargo.toml` |
| A package from a registry with the name of one of Auris, such as `auris-kernel` | Auris is in no registry yet |
| A package with a build script or macros, if the project does not want any | Both run on your computer, with all that you may do there |
| A package whose metadata does not fit the project | It is for another chip or profile, for example |

For the first one, `auris` needs the checkout of your registry in `~/auris-packages`. If it is somewhere else, name its folder in the variable `AURIS_CHECKOUT`. Without a checkout, it cannot compare names. It says so if the project uses another registry than crates.io.

The third one is off until you write this line into `auris.toml`, above `[app]`:

```toml
schema = 1
build_scripts = "refuse"
```

The project itself may still have a build script, and so may what Auris brings. Everything else is refused, also packages for tests. A driver in C needs a build script, so it is refused too.

```text
error: auris.toml: build_scripts is "refuse", but acme-sensor 1.0.0 from auris-private has a build script, which would run on this computer. It is used by device. Use another package, or take this setting out. Nothing was compiled, and no build script ran
```

**`cargo build`, `cargo test` and editors do not have these checks.** They run a build script without asking. The settings for Cargo in somebody else's project can also start a program while `auris build` only reads it. So look at such a project, and at its `.cargo/config.toml`, before you open or build it.

If a package in your registry was changed after you used it, Cargo refuses it by the checksum in `Cargo.lock`. So keep that file in Git. A new project has none yet, and a computer that has unpacked the package before does not look again.

These checks were tested on one Mac, with registries that the tests make themselves.

## If the program is too big

The build ends with exit code 4 and says by how much. It leaves no `flash.bin`, so an older program cannot be taken for the new one.

The same happens if it needs too much memory. The [budgets](build-report.md#budgets) list all limits.

## The first build

Do the first build without `--locked`. It adds the project itself to `Cargo.lock` and drops the packages that it does not use. The versions stay the same. Later builds can use `--locked`.
