# I2C

`auris-i2c-device` stands for any part that has no driver in Auris. [Use a driver](/docs/drivers/use-a-driver.md#a-crate-that-does-not-know-auris) shows it with a crate, step by step.

To install, connect and configure it, see the page of [any device on I2C](/docs/drivers/catalog/i2c-device.md).

## `I2cDevice`

```rust
pub struct I2cDevice {
    pub bus: I2cBus,
    pub address: u8,
}
```

A device on a bus, for a driver that the program brings. Other devices can be on the same bus,
also in other threads:

```rust
let mut i2c = board.clock.bus.in_thread(&cx);
i2c.write(board.clock.address, &[0])?;
```

**Fields**

| Name | Type | What it is |
|---|---|---|
| `bus` | `I2cBus` | Give `in_thread` of it to the driver. |
| `address` | `u8` | As in the board file. |

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/wiring.rs#L40)

## `I2cBus`

```rust
pub struct I2cBus { /* private */ }
```

A bus for any number of devices and threads. Copies are the same bus.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/ports/esp32/kernel/src/i2c.rs#L72)

### `I2cBus::new`

```rust
pub const fn new(bus: Bus, clock: Pin, data: Pin, config: Config) -> Self
```

Changes nothing on the pins yet. The first one with a transfer keeps the controller for ever. A
transfer on another one, with other pins or another speed, gives `Error::InUse` and sends
nothing, and so does one while an `I2c` has the controller. In a constant, wrong pins do not
compile.

**Panics.** If both lines are on one pin, or on one that is only an input.

The board module calls it, so a program does not have to.

**Parameters**

| Name | Type | What it is |
|---|---|---|
| `bus` | `Bus` | Which controller of the chip. |
| `clock` | `Pin` | The pin of SCL. |
| `data` | `Pin` | The pin of SDA. |
| `config` | `Config` | The speed. |

### `I2cBus::in_thread`

```rust
pub const fn in_thread<'a>(&self, cx: &'a ThreadCx) -> ThreadBus<'a>
```

The bus for drivers that take the `embedded-hal` trait, in this thread.

**Parameters**

| Name | Type | What it is |
|---|---|---|
| `cx` | `&'a ThreadCx` | The context of this thread, which sleeps while others have the bus. |

**Returns** `ThreadBus<'a>`

The bus with the trait `I2c`.

## `ThreadBus`

```rust
pub struct ThreadBus<'a> { /* private */ }
```

A `I2cBus` in one thread. A transaction waits until those of other threads are done, and
nothing comes in between its operations. The thread sleeps meanwhile.

Between two transactions, others can use the bus. A device does not notice that, but the
program has to make sure that only one thread at a time talks to the same device.

It has the calls of the trait `I2c` of `embedded-hal`: `read`, `write`, `write_read` and `transaction`.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/ports/esp32/kernel/src/i2c.rs#L119)

## `I2cError`

```rust
pub enum I2cError {
    NoDevice,
    Refused,
    ArbitrationLost,
    Timeout,
    ClockStuck,
    DataStuck,
    Address,
    EmptyRead,
    Incomplete,
    InUse,
}
```

Why a transfer on a bus failed.

**Variants**

| Name | What it is |
|---|---|
| `NoDevice` | No device answers to this address. |
| `Refused` | The device did not accept a byte. |
| `ArbitrationLost` | The data line was low when it should have been high. |
| `Timeout` | The clock was low for too long, or the controller did not finish in time. |
| `ClockStuck` | Something holds the clock line low, and only it can let go. |
| `DataStuck` | Something holds the data line low, and clocking did not help. |
| `Address` | The address has more than 7 bits. Nothing was sent. |
| `EmptyRead` | Reading no bytes at all is not possible in I2C. Nothing was sent. |
| `Incomplete` | The controller reported the end, but bytes are missing. |
| `InUse` | Somebody else has the controller, with other pins or another speed. Nothing was sent. Only a bus that threads share says this. `I2c::new` says `ConfigError::InUse`. |

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/ports/esp32/chip/src/i2c.rs#L83)
