# Packages

An Auris package is an ordinary Cargo crate. Cargo finds it, picks its version and writes
`Cargo.lock`. What Cargo does not know stands in `[package.metadata.auris]` of the package's own
`Cargo.toml`, and `auris build` checks it.

```toml
[package]
name = "pressure"
version = "1.0.0"
edition = "2024"

[package.metadata.auris]
schema = 1                      # version of this format
kind = "driver"
targets = ["esp32-wroom-32"]    # optional
profiles = ["micro"]            # optional
uses = ["clock.v1"]             # optional
bind = { bus = "i2c" }
stack_bytes = 200
buffer_bytes = 16
heap = false
```

A crate without this table is just a crate. Nothing here is checked for it, so any crate from
elsewhere still works.

## Settings

| Setting | For | Holds |
|---|---|---|
| `schema` | All, required | `1` |
| `kind` | All, required | `"driver"`, `"service"`, `"library"` or `"board"`. The kinds `protocol`, `template` and `tool` are planned |
| `targets` | All, required for a board | Names of files in [targets/](../targets). Leave it out if the package works on every target. A board names exactly one |
| `profiles` | All | `"nano"`, `"lite"`, `"micro"`, `"micro-plus"` or `"edge"`. Leave it out if the package works with every profile |
| `provides`, `uses` | All but a board | [Interfaces](#interfaces) |
| `bind` | Driver, required | What it is connected to |
| `stack_bytes` | Driver, required | The most stack that its own functions take, without the pin or the bus below them |
| `buffer_bytes` | Driver, required | Its buffers for data that it sends or receives, 0 for none |
| `heap` | Driver, required | Whether it needs one |

The names in `bind` are those that a [board file](board-files.md) uses for the driver. Each has one of
these words:

| Word | Is |
|---|---|
| `"input"` | A pin that is read |
| `"output"` | A pin that is driven |
| `"analog"` | A pin whose voltage is measured |
| `"i2c"` | An I2C bus |

## Interfaces

A device interface is a small trait with a version, such as `motor.telemetry.v1`. `provides` lists
those that a package has, and `uses` those that it calls. If a package uses `clock.v2` and the project
has only `clock.v1`, the build stops. If no package provides it at all, the build goes on, because the
program itself may do that.

Auris has no such interface of its own yet, so its packages list none.

## Checks

`auris build` checks every package in the program, also those that another package brings, but not
those for tests and build scripts only. It does so before Cargo compiles anything or runs a build
script. A message names the file, the line and the reason:

```text
/projects/pressure/Cargo.toml:10: HW-008: the package pressure does not support the profile micro of this project, only: edge
```

These are refused:

- An unknown setting, a missing one, or one of the wrong kind. Also a target, a profile or a word
  that this version of Auris does not know.
- A package that does not support the target or the profile of the project. That is HW-008, as for a
  [board file](board-files.md#checks).
- A driver for an I2C bus or an analog input on a target that has none. That is HW-008 too.
- A package that uses another version of an interface than the project has.

All wrong packages are reported at once, one problem for each. With `--json` they are in `problems`.

## The packages of Auris

The five packages in [drivers/](../drivers) have this metadata. They name no target and no profile,
because they know no chip. `bind` has to be the same as in the
[list of drivers](../tools/board/src/drivers.rs) that board files use, and a test compares the two.

Their `stack_bytes` were measured on 28 December 2026 in one small program for the ESP32, built with
the settings of a release, by adding up the stack of each function in the machine code. Pins, bus and
delay were empty functions outside the count. Another program can differ a little, because the
compiler puts functions together in other ways.

## Not checked yet

- What a driver says about its stack, buffers and heap. The [build report](build-report.md) measures
  the stacks and memory of the finished program.
- Whether a package really has the interfaces that it names.
- Anything, with plain `cargo build`. Only `auris build` reads the metadata.
- Whether a package has a build script. Cargo runs it on your computer, so look at a package before
  you use it.

A board file can only name the drivers of Auris so far. A program uses any other driver through
`auris-i2c-device`, as [board files](board-files.md#any-other-device-on-a-bus) show.
