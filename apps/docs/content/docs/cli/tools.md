---
description: Keep several versions of the ESP32 compiler and espflash side by side, and choose one for a project or a computer.
branch: main
code: [tools/cli/src/tools.rs, tools/cli/src/choice.rs, tools/cli/src/links.rs, tools/cli/tests/tools.rs]
---

# Versions of the tools

A computer can have several versions of the ESP32 compiler and of espflash at once. A project names the version it needs, and one computer can choose another. Auris never replaces, changes or deletes a tool that it did not install.

This was tried on one Mac, with copies of one compiler that called themselves different versions. Two compilers that really differ were not tried yet, and Linux and Windows were not tried either.

## See what is there

```bash
auris tools list
```

```text
* ESP32 compiler 1.100.0.0 with GCC 16.1.0_20260609
    1521 MB in /Users/you/.auris/toolchains/esp32-1.100.0.0-gcc-16.1.0_20260609
    installed by Auris
    in rustup: auris-esp32-1.100.0.0-gcc-16.1.0_20260609
  ESP32 compiler 1.99.0.0 with GCC 15.2.0_20251204
    1489 MB in /Users/you/.rustup/toolchains/esp
    not installed by Auris, which never changes it
    in rustup: esp
```

A `*` is at what counts in the current folder. Below the list, it says who decided that.

The ESP32 compiler is Espressif's Rust compiler and the GCC that comes with it. Both make the image, so both are in the name.

## Who decides

The first line that names a version wins.

| | Who | Where | For |
|---|---|---|---|
| 1 | The environment | `AURIS_ESP32_COMPILER`, `AURIS_ESPFLASH` | One command |
| 2 | This computer, for one project | `~/.auris/tools.toml` | You, in this project |
| 3 | This computer, for all projects | `~/.auris/tools.toml` | You |
| 4 | The project | `rust-toolchain.toml`, `auris.toml` | Everybody, in Git |
| 5 | The Auris release | Inside the `auris` command | Everybody |

`auris new` writes the compiler into `rust-toolchain.toml`. An older project has `channel = "esp"` there. That names no version, so the one of the Auris release counts, and nothing has to change.

## Choose a version

```bash
auris tools use esp32-compiler@1.99.0.0          # this project, on this computer
auris tools use esp32-compiler@1.99.0.0 --all    # all projects on this computer
auris tools use esp32-compiler --reset           # ends the choice
auris tools use espflash@4.7.0 --pin             # writes it into the project, for everybody
```

After the `@` comes a version, a path, or for the compiler the name of a toolchain in rustup. A missing version is installed after a yes. A GCC of your choice goes after the version, as in `esp32-compiler@1.99.0.0-gcc-15.2.0_20251204`.

| Option | Meaning |
|---|---|
| `--all` | For all projects on this computer |
| `--pin` | Writes the version into the project. Without a version, it writes those of the Auris release |
| `--reset` | Ends the choice of this computer |
| `--yes` | Installs a missing version without asking |
| `--json` | Prints the result as JSON, and never asks |

Each build shows a version that did not come from the Auris release, and who chose it. It warns if this Auris was not tested with that version. The [report](build-report.md) and the file beside a [signed release](ota.md) name the tools too.

## Remove a version

```bash
auris tools remove esp32-compiler@1.99.0.0
```

This deletes the folder, after a yes. It refuses a tool that Auris did not install, and one that this computer has chosen. A choice for a project whose folder is gone does not count. For a compiler that is only a second name for your own `esp`, the same applies, and only that name goes.

## Cargo without auris

Auris gives each compiler a name in rustup, such as `auris-esp32-1.100.0.0-gcc-16.1.0_20260609`. So `cargo build` and editors find the compiler that the project names. `auris tools use` also sets rustup's own override for the project folder. If you have set one there yourself, it stays, and `auris` tells you. `--reset` takes away only an override that `auris` set.

- `--all` does not reach Cargo without `auris`. rustup has no such choice.
- Plain Cargo does not notice if only the GCC has changed. `auris build` does, and then builds everything for the chip again.
