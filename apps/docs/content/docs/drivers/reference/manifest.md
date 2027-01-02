---
description: Every setting under package.metadata.auris in the Cargo.toml of a driver.
branch: main
code:
  - docs/packages.md
  - tools/board/src/package.rs
---

# The manifest of a driver

A driver says in its `Cargo.toml` what it is and what it needs. `auris build` and `auris add` read that, and run no code of the package for it. A mistake is an error with its line. [Create a driver](../create.md#2-start-with-a-template) has a whole example.

## `[package.metadata.auris]`

| Setting | Values | |
|---|---|---|
| `schema` | `1` | Required. The version of this format |
| `kind` | `"driver"` | Required. A package can also be a `"service"`, a `"library"` or a `"board"` |
| `adi` | `1` or `2` | Required. The version of the driver interface |
| `device` | Such as `"Opt3001"` | Required with `adi = 2`. The name of the type |
| `provides` | Such as `["sensor.light.v1"]` | Required with `adi = 2`. The [kinds of device](../device-classes.md#what-there-is) |
| `stack_bytes` | A number | Required. The most stack that its functions take |
| `heap` | `true` or `false` | Required. Whether it needs a heap |
| `buffer_bytes` | A number | 0 without it |
| `c_code` | `true` or `false` | Required as `true` if the package [has C code](../c-drivers.md) |
| `chips` | Such as `["esp32"]` | Without it, the driver works on every chip |
| `profiles` | `"nano"`, `"lite"`, `"micro"`, `"micro-plus"`, `"edge"` | Without it, it works with every [profile](../../boards/profiles.md) |
| `uses` | Such as `["light.v1"]` | Interfaces of others that it needs |

## Which version of the driver interface

| | `adi = 1` | `adi = 2` |
|---|---|---|
| A board file can name it | No, except for those of Auris | Yes |
| Its `new` | As you like | [Fixed](../create.md#3-the-type-and-new) |
| Its traits | Mostly those of `embedded-hal` | The trait of its kind, async |
| Its kind | Can be missing | Has to be one that Auris knows |
| Options | No | Yes |

## `[package.metadata.auris.bind.<name>]`

One table for each thing that the driver is connected to. There has to be at least one. The name is the field in `Bind`, and the name in `bind` of the board file.

| `type` | `adi = 1` | `adi = 2` | The driver gets |
|---|---|---|---|
| `"gpio-input"` | Yes | Yes | `InputPin` of `embedded-hal` |
| `"gpio-output"` | Yes | Yes | `OutputPin` |
| `"pwm"` | No | Yes | `SetDutyCycle` |
| `"i2c"` | Yes | Yes, one at most | `I2c`, with `adi = 2` that of `embedded-hal-async` |
| `"analog-input"`, `"uart"`, `"one-wire"` | Yes | No | |
| `"bit-output"` | No | Yes | [`BitOutput`](device-classes/for-drivers.md#an-output-for-bits) of `auris-device` |
| `"spi"` | No | Planned | |

With `adi = 2`, `i2c` also takes `addresses`, a list of numbers from `0x08` to `0x77`. The board file can use only these.

## `[package.metadata.auris.options.<name>]`

Only with `adi = 2`. Each is a setting in the board file.

| `type` | Other settings | In Rust |
|---|---|---|
| `"flag"` | `default` | A `bool` in `Options` |
| `"choice"` | `values`, `default` | An enum with the name of the option. `half-lux` becomes `HalfLux` |
| `"number"` | `min` and `max`, or `one_of`, and `default` | A `u32` in `Options` |
| `"size"` | `min`, `max`, `default` | A number in the type of the driver, such as a number of LEDs |

- An option without a `default` has to be in the board file. A `flag` without one is `false`.
- Names have small letters, digits and `_`, and start with a letter. A word of Rust is not possible.
- These names are taken: `driver`, `class`, `bind`, `address`, `pull`, `active_low` and `frequency_hz`.

[Packages](../../../../../../docs/packages.md) has the format for the other kinds of packages too.
