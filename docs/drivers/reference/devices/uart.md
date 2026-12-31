# Serial line

The board module has one of these for each UART that the board file names. [Serial lines](/docs/drivers/serial-lines.md) shows them in use, and says what was tested. **No real part was tried yet.**

```toml
[buses.uart1]
type = "uart"
bind = { tx = 17, rx = 16 }
baud = 9600
```

## `Uart`

```rust
pub struct Uart(/* private */);
```

A device on a serial line. It receives from the start, also while flash is written, and
the bytes wait in a buffer of 512. One thread has it.

UART1 or UART2, with its pins, its speed and its frame from the board file.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/wiring/uart.rs#L19)

### `Uart::read`

```rust
pub fn read(
    &mut self,
    cx: &ThreadCx,
    buffer: &mut [u8],
    deadline: Deadline,
) -> Result<usize, UartError>
```

Waits for input and returns how many bytes there are now: at least one, and no more than fit
into `buffer`. For an empty `buffer`, that is 0 at once.

If bytes were dropped or damaged, this first returns those before that place, then
`UartError::Lost` once, and only then those behind it.

Also says where input is missing: first come the bytes before that place, then `UartError::Lost` once, then those behind it.

**Parameters**

| Name | Type | What it is |
|---|---|---|
| `cx` | `&ThreadCx` | The context of this thread, which sleeps until something comes. |
| `buffer` | `&mut [u8]` | Where the bytes go. |
| `deadline` | `Deadline` | When to give up. |

**Returns** `Result<usize, UartError>`

How many bytes there are in `buffer` now.

### `Uart::write`

```rust
pub fn write(
    &mut self,
    cx: &ThreadCx,
    bytes: &[u8],
    deadline: Deadline,
) -> Result<(), UartError>
```

Returns when the hardware has all bytes. The last ones, up to 126, may still be on their
way: see `flush`.

At the deadline, the first part of the bytes may already be on its way.

**Parameters**

| Name | Type | What it is |
|---|---|---|
| `cx` | `&ThreadCx` | The context of this thread, which sleeps while the hardware is full. |
| `bytes` | `&[u8]` | What to send. |
| `deadline` | `Deadline` | When to give up. |

### `Uart::flush`

```rust
pub fn flush(&mut self, cx: &ThreadCx, deadline: Deadline) -> Result<(), UartError>
```

Waits until the last bit has left.

Use it before you switch off the device, for example.

**Parameters**

| Name | Type | What it is |
|---|---|---|
| `cx` | `&ThreadCx` | The context of this thread, which sleeps meanwhile. |
| `deadline` | `Deadline` | When to give up. |

### `Uart::in_thread`

```rust
pub fn in_thread<'a>(&'a mut self, cx: &'a ThreadCx, limit: Duration) -> ThreadUart<'a>
```

The port for code that takes the traits `Read` and `Write` of `embedded-io`, in this thread.
Those know no deadline, so each single `read`, `write` and `flush` has this long, and one that
takes longer is an error. A `write` takes less than all if there is room for some.

`read_exact` and `write_all` make several of these calls, and can take that long for each. If
`read_exact` fails, the bytes that it had already are gone. So `read` with one
deadline is better for an answer that has to come in time.

For code that takes the traits `Read` and `Write` of `embedded-io`.

**Parameters**

| Name | Type | What it is |
|---|---|---|
| `cx` | `&'a ThreadCx` | The context of this thread. |
| `limit` | `Duration` | How long each single call may take. |

**Returns** `ThreadUart<'a>`

The port with those traits.

## `ThreadUart`

```rust
pub struct ThreadUart<'a> { /* private */ }
```

A `Uart` in one thread, with the traits `Read` and `Write` of `embedded-io`.

It has the calls of `embedded-io`, such as `read_exact` and `write_all`. Each single `read`, `write` and `flush` ends after the limit that `in_thread` got. `read_exact` and `write_all` make several of them, and can take that long for each. If `read_exact` fails, the bytes that it had already are gone.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/ports/esp32/kernel/src/uart.rs#L267)

## `UartError`

```rust
pub enum UartError {
    TimedOut,
    Lost(Lost),
    NoPin,
}
```

Why nothing, or not everything, was read or sent.

**Variants**

| Name | What it is |
|---|---|
| `TimedOut` | Nothing came in time, or not all was sent in time. The first part of it may be on its way. |
| `Lost` | Here, bytes are missing in the input. The next read goes on behind them. |
| `NoPin` | The port has no pin for this direction. |

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/ports/esp32/kernel/src/uart.rs#L21)

## `LostInput`

```rust
pub struct LostInput {
    pub buffer_full: u32,
    pub fifo_full: u32,
    pub damaged: u32,
}
```

What is missing at one place of the input. At least one of the numbers is not 0.

What `UartError::Lost` holds.

**Fields**

| Name | Type | What it is |
|---|---|---|
| `buffer_full` | `u32` | Bytes that were dropped because the program did not take them in time. |
| `fifo_full` | `u32` | How often the hardware ran full, because the interrupt came too late. Each time, some bytes in a row are missing, about 128 or more. Nobody knows how many. |
| `damaged` | `u32` | Bytes that were dropped because one or more of them were damaged, for example by the wrong speed. The hardware does not say which, so up to 128 are dropped together. |

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/ports/esp32/chip/src/uart/buffer.rs#L22)

## `Parity`

```rust
pub enum Parity {
    #[default]
    None,
    Even,
    Odd,
}
```

A bit after each byte that shows whether one of the others was damaged.

The board file sets it. Both ends of the line need the same.

**Variants**

| Name | What it is |
|---|---|
| `None` | No such bit. This is the usual one. |
| `Even` | The bit makes the number of ones even. |
| `Odd` | The bit makes the number of ones odd. |

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/ports/esp32/chip/src/uart.rs#L71)
