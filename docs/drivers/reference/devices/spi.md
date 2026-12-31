# SPI

`auris-spi-device` stands for any part on SPI. [A device on SPI](/docs/sdk/devices.md#a-device-on-spi) shows it in use. Its test passes on the ESP32 with nothing connected. **No real part was tried yet.**

To install, connect and configure it, see the page of [any device on SPI](/docs/drivers/catalog/spi-device.md).

## `SpiDevice`

```rust
pub struct SpiDevice { /* private */ }
```

A device on a bus, with its own chip select, speed and mode. Other devices can be on the same bus,
also in other threads.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/ports/esp32/kernel/src/spi.rs#L123)

### `SpiDevice::in_thread`

```rust
pub const fn in_thread<'a>(&'a mut self, cx: &'a ThreadCx) -> ThreadSpi<'a>
```

The device for drivers that take the `SpiDevice` trait of `embedded-hal`, in this thread.

**Parameters**

| Name | Type | What it is |
|---|---|---|
| `cx` | `&'a ThreadCx` | The context of this thread, which sleeps while others have the bus. |

**Returns** `ThreadSpi<'a>`

The device with the trait `SpiDevice`.

## `ThreadSpi`

```rust
pub struct ThreadSpi<'a> { /* private */ }
```

A `SpiDevice` in one thread. A transaction waits until those of other threads are done, and
nothing comes in between its operations. The chip select is low from its start to its end.

The thread sleeps while others have the bus, and while 64 bytes or the rest of them take longer
than 20 us. A shorter piece is waited for.

It has the calls of the trait `SpiDevice` of `embedded-hal`: `read`, `write`, `transfer`, `transfer_in_place` and `transaction`. The chip select is low from the start of a transaction to its end. The thread sleeps while others have the bus, and while a piece of up to 64 bytes takes longer than 20 us.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/ports/esp32/kernel/src/spi.rs#L156)

## `SpiError`

```rust
pub enum SpiError {
    Stuck,
}
```

Why a transfer failed. SPI has no way to notice that a device is missing.

**Variants**

| Name | What it is |
|---|---|
| `Stuck` | The controller did not finish in time. It makes the clock itself, so only a fault can cause this. It was reset, and the next transfer starts from the beginning. |

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/ports/esp32/chip/src/spi.rs#L139)

## `SpiBus`

```rust
pub struct SpiBus { /* private */ }
```

The lines that several devices share. A program talks to a `SpiDevice` on it. Copies are the same
bus.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/ports/esp32/kernel/src/spi.rs#L73)

### `SpiBus::new`

```rust
pub const fn new(bus: Bus, clock: Pin, mosi: Option<Pin>, miso: Option<Pin>) -> Self
```

Changes nothing on the pins yet. Only one per controller, and nothing else may use the
controller: a transfer on a second one, with other pins, panics. In a constant, wrong pins do
not compile.

**Panics.** If two lines are on one pin, the clock or `mosi` is on one that is only an input, or there is
neither `mosi` nor `miso`.

The board module calls it, so a program does not have to.

**Parameters**

| Name | Type | What it is |
|---|---|---|
| `bus` | `Bus` | Which controller of the chip. |
| `clock` | `Pin` | The pin of SCK. |
| `mosi` | `Option<Pin>` | The pin to the devices, if there is one. |
| `miso` | `Option<Pin>` | The pin from the devices, if there is one. |
