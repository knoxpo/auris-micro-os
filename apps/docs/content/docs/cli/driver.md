---
description: Start a driver of your own from a template that passes its tests, and run them on your computer.
branch: main
code: [tools/cli/src/driver.rs, scripts/driver_pages_test.py]
---

# auris driver

## auris driver new

```bash
auris driver new acme-opt3001 --kind light-sensor
```

Writes a driver package in a folder of that name. Run it beside your projects, and not inside one. In a terminal, `auris driver new` alone asks for the name and the kind.

| Kind | For | Who makes the driver |
|---|---|---|
| `light` | A light on a pin | The board file |
| `dimmable-light` | A light with a brightness, on PWM | The board file |
| `light-sensor` | A light sensor on I2C | The board file |
| `i2c` | Any other part on I2C, such as for a temperature | Your program |
| `spi` | Any part on SPI, such as a display | Your program |
| `c` | Any part on I2C, with code in C and an adapter in Rust | Your program |

There is no template for 1-Wire yet. For a part on SPI, `Cargo.toml` says `kind = "library"`, because a [manifest](../drivers/reference/manifest.md) cannot name an SPI bus yet.

The package works as it is, for a part that does not exist. These files are in it:

| File | Holds |
|---|---|
| `Cargo.toml` | What the driver is and what it needs, for the [board file and `auris build`](../drivers/reference/manifest.md) |
| `src/lib.rs` | The driver |
| `src/tests.rs` | A pretended part, and the tests |
| `src/driver.c`, `src/driver.h`, `build.rs` | Only with `c`: the C code and what compiles it |
| `README.md` | How a project uses it: the command, the board file and the program |
| `rust-toolchain.toml`, `Cargo.lock` | The compiler and the versions that Auris was tested with |

Each place that you have to change says `CHANGE`. [Create a driver](../drivers/create.md) goes through them.

| Option | Meaning |
|---|---|
| `--kind <KIND>` | One of those above |
| `--os-path <DIR>` | Not for an installed command. One that you [built yourself](../contributing/setup.md#build-the-command) needs it in scripts |
| `--json` | Prints the result as JSON, and never asks |

A name follows the [rules for projects](new.md#names). Take a prefix of your own, such as `acme-`. Names with `auris-` are refused, because they belong to Auris. The type in the code gets the name without the prefix: `Opt3001` for `acme-opt3001`.

## auris driver test

```bash
auris driver test
```

Run it in the folder of the driver. It checks the settings for Auris in `Cargo.toml`, and then runs the tests on your computer. It needs no project and no board. For the tests of a project, on the board, there is [`auris test`](test.md).
