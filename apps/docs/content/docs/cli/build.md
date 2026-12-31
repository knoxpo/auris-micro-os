---
description: Compile the program and its bootloader, check both, and make one file for the flash.
branch: phase/5-packages-and-power
code:
  - tools/cli/src/build.rs
  - tools/cli/src/release_shell.rs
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

If the project has a [time zone](../sdk/clock.md), a line `time zone` says in words what `auris` has understood, such as `1 hour ahead of UTC, and 2 hours in summer`.

If the program has the [shell](../sdk/shell.md), a line `shell` says who can use it. A program with an open one is not signed for [signed start](../ota/signed-start.md), and a warning says so if there is a key for that.

If the program has [log messages](../sdk/log.md), a line `log texts` names the file with their texts. If only a text changes, that is another build with its own build ID and file. There is a warning if no thread sends them.

| Option | Meaning |
|---|---|
| `--release` | Makes [a release](#a-release) |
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

## A release

```bash
auris build --release
```

A build without `--release` is for development. Today the two differ only if the program has the [shell](../sdk/shell.md), which is open in development. In a release it is left out, or it wants a signature. `[services.shell]` in `auris.toml` [says which](../sdk/shell.md#in-a-release). If it does not, `auris` asks, and writes the answer there. In a script it fails and names the lines to add.

At the end, `auris` looks into the finished program. If the shell in it is open after all, for example because a package starts one in its own way, the build fails.

`auris ota sign` always makes a release. So does `auris flash` for a board with signed start on.

## Which compiler

The project, or this computer, can name another version of the ESP32 compiler or of espflash than the Auris release. Each build then shows the version and who chose it. If the compiler or its GCC is not the one of the last build, everything for the chip is built again. [Versions of the tools](tools.md) has the rest.

## Packages that it refuses

These stop the build with exit code 1, before anything is compiled and before a build script runs:

| Refused | Why |
|---|---|
| A package whose name has the prefix of a [marketplace](marketplace.md), from anywhere else, crates.io included. What Auris itself brings is left out | It is somebody else's package. Perhaps `registry-index` is missing in `Cargo.toml` |
| One crate name from two places, if one is a registry other than crates.io or has data for Auris | A board file names a driver by its crate name alone |
| A package from a registry with the name of one of Auris, such as `auris-kernel` | Except `auris-device`, Auris is in no registry |
| An entry for `auris-device` in `[patch]` with another tag, address or folder than `auris`, or than the `auris` that `[patch]` puts in its place | The program would have two copies of it. The message names the line to change |
| A second copy of `auris-device`, such as a driver from the registry without that entry | The message has the lines to add. If the entry is there, the driver needs a newer Auris |
| A package from Git with a name of a marketplace or of Auris, if the project does not name its address | Another package from Git has brought it, from a place that you did not choose. If the address is right, name it in `Cargo.toml` too, under `[dependencies]` or `[patch]` |
| A package with a build script or macros, if the project does not want any | Both run on your computer, with all that you may do there |
| A package whose metadata does not fit the project | It is for another chip or profile, for example |

For the first one, `auris` needs only its list of marketplaces, and no clone and no network. If the program takes packages from a registry that is no marketplace of yours, it says so. So a marketplace with a prefix such as `serde-` refuses every project that uses `serde_derive` from crates.io.

The check for build scripts and macros is off until you write this line into `auris.toml`, above `[app]`:

```toml
schema = 1
build_scripts = "refuse"
```

The project itself may still have a build script, and so may what Auris brings. Everything else that this build would compile is refused. A driver in C needs a build script, so it is refused too.

A package that this build does not compile does not stop it: one that is only for tests, only for programs on your computer, or only for another tool in the same workspace. Its build script does not run in `auris build`, but it does in `cargo test`, `cargo build` or an editor that builds it.

```text
error: auris.toml: build_scripts is "refuse", but acme-sensor 1.0.0 from acme/auris-packages has a build script, which would run on this computer. It is used by device. Use another package, or take this setting out. Nothing was compiled, and no build script ran
```

**`cargo build`, `cargo test` and editors do not have these checks.** They run a build script without asking. The settings for Cargo in somebody else's project can also start a program while `auris build` only reads it. So look at such a project, and at its `.cargo/config.toml`, before you open or build it.

**A project can also replace the source behind a marketplace and keep its address.** The setting for that is a `[source]` table in its `.cargo/config.toml`. [`auris add`](add.md) refuses such a project. `auris build` compares only the address, so a package of somebody else then passes. Only the checksums in a `Cargo.lock` that you already trust tell.

`auris build` uses only the `Cargo.lock` of the project. If the settings for Cargo name another file, Cargo can stop with a message about `--locked`. Take `lockfile-path` out of the settings then.

If a package in a marketplace was changed after you used it, Cargo refuses it by the checksum in `Cargo.lock`. So keep that file in Git. A new project has none yet, and a computer that has unpacked the package before does not look again.

These checks were tested on one Mac, with marketplaces that the tests make themselves.

## If the program is too big

The build ends with exit code 4 and says by how much. It leaves no `flash.bin`, so an older program cannot be taken for the new one.

The same happens if it needs too much memory. The [budgets](build-report.md#budgets) list all limits.

## The first build

Do the first build without `--locked`. It adds the project itself to `Cargo.lock` and drops the packages that it does not use. The versions stay the same. Later builds can use `--locked`.
