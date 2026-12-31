---
description: A serial line, with reading, writing, lost input and the traits of embedded-io.
branch: main
code:
  - tools/board/src/drivers.rs
  - crates/auris/src/wiring/uart.rs
  - ports/esp32/kernel/src/uart.rs
  - ports/esp32/chip/src/uart/buffer.rs
  - ports/esp32/chip/src/uart.rs
---

# Serial line

The board module has one of these for each UART that the board file names. [Serial lines](../../serial-lines.md) shows them in use, and says what was tested. **No real part was tried yet.**

```toml
[buses.uart1]
type = "uart"
bind = { tx = 17, rx = 16 }
baud = 9600
```

::api crates/auris/src/wiring/uart.rs Uart
- Uart: UART1 or UART2, with its pins, its speed and its frame from the board file.
- read: Also says where input is missing: first come the bytes before that place, then `UartError::Lost` once, then those behind it.
- read.cx: The context of this thread, which sleeps until something comes.
- read.buffer: Where the bytes go.
- read.deadline: When to give up.
- read.returns: How many bytes there are in `buffer` now.
- write: At the deadline, the first part of the bytes may already be on its way.
- write.cx: The context of this thread, which sleeps while the hardware is full.
- write.bytes: What to send.
- write.deadline: When to give up.
- flush: Use it before you switch off the device, for example.
- flush.cx: The context of this thread, which sleeps meanwhile.
- flush.deadline: When to give up.
- in_thread: For code that takes the traits `Read` and `Write` of `embedded-io`.
- in_thread.cx: The context of this thread.
- in_thread.limit: How long each single call may take.
- in_thread.returns: The port with those traits.

::api ports/esp32/kernel/src/uart.rs ThreadUart
- ThreadUart: It has the calls of `embedded-io`, such as `read_exact` and `write_all`. Each single `read`, `write` and `flush` ends after the limit that `in_thread` got. `read_exact` and `write_all` make several of them, and can take that long for each. If `read_exact` fails, the bytes that it had already are gone.

::api ports/esp32/kernel/src/uart.rs UartError

::api ports/esp32/chip/src/uart/buffer.rs Lost as LostInput
- Lost: What `UartError::Lost` holds.

::api ports/esp32/chip/src/uart.rs Parity
- Parity: The board file sets it. Both ends of the line need the same.
- Parity.None: No such bit. This is the usual one.
- Parity.Even: The bit makes the number of ones even.
- Parity.Odd: The bit makes the number of ones odd.
