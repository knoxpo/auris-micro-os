# Driver packages

Each driver is a package of its own that knows no chip and no kernel. A program on Auris uses the [devices](/docs/drivers/reference/devices.md) instead, which connect these to both. [The rules](/docs/drivers/inside.md) are the same for all.

[All drivers](/docs/drivers/catalog.md) lists them. The page of each has the calls of the package under "Without a board file".

## `auris-one-wire`

This is no driver itself. It has the trait, the errors, the addresses and the search, which are [in `auris::wiring` too](/docs/drivers/reference/devices/one-wire.md). A driver for another 1-Wire part starts here.

## `checksum`

```rust
pub const fn checksum(bytes: &[u8]) -> u8
```

The checksum of 1-Wire: 8 bits, x^8 + x^5 + x^4 + 1, lowest bit first. With the checksum itself at
the end of `bytes`, the result is 0.

**Parameters**

| Name | Type | What it is |
|---|---|---|
| `bytes` | `&[u8]` | What arrived, with or without its checksum. |

**Returns** `u8`

The checksum, or 0 if `bytes` ends with the right one.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/one-wire/src/lib.rs#L91)

## `MATCH`

```rust
pub const MATCH: u8 = 0x55;
```

The next 8 bytes choose one device. The others are silent until the next reset.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/one-wire/src/lib.rs#L16)

## `SKIP`

```rust
pub const SKIP: u8 = 0xCC;
```

Speaks to every device at once. Only one of them may answer.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/one-wire/src/lib.rs#L18)
