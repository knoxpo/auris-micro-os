# 1-Wire

The board module has one of these for each 1-Wire bus of the board file. For a DS18B20, use [the driver](/docs/drivers/reference/devices/temperature.md).

```toml
[buses.onewire0]
type = "one-wire"
bind = { data = 4 }
pull_up_ohms = 4700
```

## `OneWire`

```rust
pub struct OneWire(/* private */);
```

A 1-Wire bus, for any number of devices and threads. Copies are the same bus.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/wiring/one_wire.rs#L17)

### `OneWire::in_thread`

```rust
pub fn in_thread<'a>(&self, cx: &'a ThreadCx) -> ThreadOneWire<'a>
```

The bus for this thread alone, until the program drops what it gets. Other threads wait for it
here, for as long as that takes. Use it with the trait `OneWireTrait`, and with
`OneWireSearch` for the addresses of the devices.

**Panics.** If this thread has the bus already.

**Parameters**

| Name | Type | What it is |
|---|---|---|
| `cx` | `&'a ThreadCx` | The context of this thread, which sleeps while others have the bus. |

**Returns** `ThreadOneWire<'a>`

The bus with the trait `OneWireTrait`.

## `ThreadOneWire`

```rust
pub struct ThreadOneWire<'a> { /* private */ }
```

A `OneWireBus` while one thread has it. The thread sleeps while the hardware works.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/ports/esp32/kernel/src/one_wire.rs#L63)

## `OneWireTrait`

```rust
pub trait OneWireTrait {
    fn reset(&mut self) -> Result<(), Error>;

    fn exchange(&mut self, bits: u8, count: u8) -> Result<u8, Error>;

    fn write(&mut self, bytes: &[u8]) -> Result<(), Error>;

    fn read(&mut self, bytes: &mut [u8]) -> Result<(), Error>;

    fn select(&mut self, address: Option<&Address>) -> Result<(), Error>;
}
```

A 1-Wire bus on which this program is the master.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/one-wire/src/lib.rs#L40)

### `OneWireTrait::reset`

```rust
fn reset(&mut self) -> Result<(), Error>;
```

Starts afresh, and finds out whether any device is there.

### `OneWireTrait::exchange`

```rust
fn exchange(&mut self, bits: u8, count: u8) -> Result<u8, Error>;
```

Sends the lowest `count` bits, 1 to 8 of them, starting with the lowest. Returns what the line
showed: a device can turn a 1 into a 0. So to read, send ones. The bits above `count` are 0.

**Parameters**

| Name | Type | What it is |
|---|---|---|
| `bits` | `u8` | What to send. A one lets the device answer. |
| `count` | `u8` | How many bits, 1 to 8. |

**Returns** `Result<u8, Error>;`

What the line showed.

### `OneWireTrait::write`

```rust
fn write(&mut self, bytes: &[u8]) -> Result<(), Error>;
```

Sends these bytes. A device that talks at the same time is `Error::Disturbed`.

**Parameters**

| Name | Type | What it is |
|---|---|---|
| `bytes` | `&[u8]` | What to send. |

### `OneWireTrait::read`

```rust
fn read(&mut self, bytes: &mut [u8]) -> Result<(), Error>;
```

Fills `bytes` with what the chosen device sends. Without one, all of them are `0xFF`.

**Parameters**

| Name | Type | What it is |
|---|---|---|
| `bytes` | `&mut [u8]` | Where the answer goes. |

### `OneWireTrait::select`

```rust
fn select(&mut self, address: Option<&Address>) -> Result<(), Error>;
```

Resets, and speaks to the device with this address from then on, or to all of them.

**Parameters**

| Name | Type | What it is |
|---|---|---|
| `address` | `Option<&Address>` | The device, or `None` for all of them. |

## `OneWireSearch`

```rust
pub struct OneWireSearch { /* private */ }
```

Finds the addresses of all devices, one with each `next`. In between, the bus can be
used for something else.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/one-wire/src/lib.rs#L135)

### `OneWireSearch::new`

```rust
pub const fn new() -> Self
```

A search that begins with the first device. It does nothing on the bus yet.

### `OneWireSearch::next`

```rust
pub fn next(&mut self, bus: &mut impl Bus) -> Result<Option<Address>, Error>
```

The next address, or `None` after the last one. After an error, the same call can be made
again. If it fails several times, start a new search: a disturbance can have shown a device
that is not there. A device that comes or goes meanwhile can be missed.

**Parameters**

| Name | Type | What it is |
|---|---|---|
| `bus` | `&mut impl Bus` | The bus to look on. It is the same one in each call. |

**Returns** `Result<Option<Address>, Error>`

An address, `None` at the end, or why the search failed.

```rust
fn list(cx: &ThreadCx, bus: &OneWire) -> Result<(), OneWireError> {
    let mut bus = bus.in_thread(cx);
    let mut search = OneWireSearch::new();
    while let Some(address) = search.next(&mut bus)? {
        println!("{:x?}", address.bytes());
    }
    Ok(())
}
```

## `OneWireAddress`

```rust
pub struct OneWireAddress(/* private */);
```

What the maker has burned into each device. No two have the same.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/one-wire/src/lib.rs#L108)

### `OneWireAddress::new`

```rust
pub const fn new(bytes: [u8; 8]) -> Result<Self, Error>
```

As it is on the bus: the family first, and the checksum last. Fails with
`Error::Checksum` if that does not fit, and also for eight zeros, which a shorted line
gives.

**Parameters**

| Name | Type | What it is |
|---|---|---|
| `bytes` | `[u8; 8]` | All eight, with the checksum. |

**Returns** `Result<Self, Error>`

The address, or `Error::Checksum`.

### `OneWireAddress::bytes`

```rust
pub const fn bytes(&self) -> [u8; 8]
```

The eight bytes, as they are on the bus.

### `OneWireAddress::family`

```rust
pub const fn family(&self) -> u8
```

What kind of device it is, such as `0x28` for a DS18B20.

## `OneWireError`

```rust
pub enum OneWireError {
    NoDevice,
    Shorted,
    Disturbed,
    Checksum,
    Stuck,
}
```

Why something on a 1-Wire bus failed. After any of these, the next `Bus::reset` starts afresh.

**Variants**

| Name | What it is |
|---|---|
| `NoDevice` | Nobody answered. |
| `Shorted` | The line stays low, so it is connected to ground, or a device is broken. A missing pull-up resistor looks the same. |
| `Disturbed` | The line did not show what was sent, or an answer broke off. A device may have been connected or taken away just then, or two talk at once. |
| `Checksum` | The checksum does not fit what arrived. |
| `Stuck` | The hardware of the chip did not finish in time. |

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/one-wire/src/lib.rs#L24)
