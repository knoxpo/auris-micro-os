---
description: The devices, the kinds of devices, the packages and the manifest, each item with its own page.
branch: main
code:
  - crates/auris/src/wiring.rs
---

# Driver reference

| Part | For |
|---|---|
| [Devices](devices/index.md) | What a program gets from the board file, such as `board.bell` |
| [Kinds of devices](device-classes/index.md) | The traits, values and errors that all drivers of a kind share |
| [Driver packages](packages.md) | The drivers themselves, for use without Auris too |
| [The manifest](manifest.md) | What a driver says about itself in `Cargo.toml` |

Each page has the signature of each call, its parameters, what it returns, and the errors. How to install, connect and configure a part is in [All drivers](../catalog/index.md).

## All names

::api-index drivers/reference
