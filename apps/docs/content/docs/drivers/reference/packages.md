---
description: The drivers as packages without Auris, and what every device on a 1-Wire bus shares.
branch: main
code: [drivers/gpio-button/src/lib.rs, crates/one-wire/src/lib.rs]
---

# Driver packages

Each driver is a package of its own that knows no chip and no kernel. A program on Auris uses the [devices](devices/index.md) instead, which connect these to both. [The rules](../inside.md) are the same for all.

[All drivers](../catalog/index.md) lists them. The page of each has the calls of the package under "Without a board file".

## `auris-one-wire`

This is no driver itself. It has the trait, the errors, the addresses and the search, which are [in `auris::wiring` too](devices/one-wire.md). A driver for another 1-Wire part starts here.

::api-inside crates/one-wire/src/lib.rs checksum
- checksum.bytes: What arrived, with or without its checksum.
- checksum.returns: The checksum, or 0 if `bytes` ends with the right one.

::api-inside crates/one-wire/src/lib.rs MATCH

::api-inside crates/one-wire/src/lib.rs SKIP
