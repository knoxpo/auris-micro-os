---
description: Talk to a device with a serial line on UART1 or UART2, and hear about every byte that was lost.
branch: phase/5-packages-and-power
code:
  - crates/auris/src/wiring/uart.rs
  - ports/esp32/kernel/src/uart.rs
  - ports/esp32/chip/src/uart.rs
  - ports/esp32/chip/src/uart/buffer.rs
  - ports/esp32/chip/src/uart/line.rs
  - examples/esp32/uart-test/src/main.rs
---

# Serial lines

A GPS receiver, a radio module or another board often talks over a serial line: one wire for each direction, and an agreed speed. The ESP32 has two UARTs for that, UART1 and UART2. UART0 is the [console](../boards/espressif/esp32-devkit-v1/serial-and-pins.md), and a program cannot use it for anything else.

**This works on the ESP32 with the two ports joined inside the chip, at 300 to 921,600 baud. The [results](../../../../../benchmarks/serial-lines-esp32.txt) are of 29 December 2026. No real device and no long wire was tried yet.**

## In the board file

```toml
[buses.uart1]                   # uart1 or uart2
type = "uart"
bind = { tx = 17, rx = 16 }     # tx goes to the device, rx comes from it
baud = 9600
```

| Setting | Can be |
|---|---|
| `bind` | `tx`, `rx`, or both |
| `baud` | 300 to 921,600. It has to be there |
| `parity` | `"none"`, `"even"` or `"odd"`. Without it, there is none |
| `stop_bits` | 1 or 2. Without it, 1 |

A byte always has 8 bits. There is no flow control, so a device that needs the lines RTS and CTS does not work.

A line has one device at its other end. So it needs no entry under `[devices]`, and the port itself is in the [board module](../sdk/board-module.md).

## In a program

```rust
use auris::{Deadline, Duration, ThreadCx, println, wiring::{Uart, UartError}};

fn ask(cx: &ThreadCx, line: &mut Uart) -> Result<(), UartError> {
    let deadline = Deadline::at(cx.now() + Duration::from_millis(500));
    line.write(cx, b"VERSION\r\n", deadline)?;
    let mut answer = [0; 64];
    let count = line.read(cx, &mut answer, deadline)?;
    println!("{:?}", &answer[..count]);
    Ok(())
}
```

- `read` returns as soon as there is something. An answer can come in several parts, so read until it is complete.
- `write` returns when the hardware has all bytes. The last ones, up to 126, may still be on their way. `flush` waits until the last bit has left.
- The thread sleeps while it waits, and every wait ends at the deadline.
- A port belongs to one thread, which reads and writes.

The line to the device is high from `Board::take` on, which means that nothing is sent. After a panic, the hardware finishes the bytes that it already has. The input has the pull-up of its pin, so that a missing device is quiet. GPIO34 to GPIO39 have none, so they need a resistor on the board.

## Lost bytes

The port receives from `Board::take` on, also while flash is written. 512 bytes can wait for the program. That is half a second at 9600 baud, but only 5.5 ms at 921,600 baud. One erase of flash took up to 24 ms on the ESP32, and no thread runs meanwhile. So a fast device can send more than fits, for example during an update.

Nothing is ever missing without a word:

```steps What a program reads when something was lost
# The bytes before that place | As if nothing had happened
# UartError::Lost, once | With how much is missing
# The bytes behind it | Look for the start of the next message here
```

| Field of `Lost` | Counts |
|---|---|
| `buffer_full` | Bytes that were dropped because the program did not take them in time |
| `fifo_full` | How often the hardware ran full because the interrupt came too late. Each time, about 128 bytes or more are missing |
| `damaged` | Bytes that were dropped because one or more of them were damaged. The hardware does not say which one, so up to 128 are dropped together |

Many damaged bytes mostly mean that the speed or the parity is wrong. Without parity, a damaged byte can look like a good one. So a message needs a checksum if a wrong byte would do harm.

If the device is already sending when the port starts, the first byte can be wrong.

## With other packages

Many drivers and parsers take the traits `Read` and `Write` of `embedded-io`. `in_thread` gives a port with these traits. They know no deadline, so `in_thread` takes a limit:

```rust
use auris::embedded_io::{Read, ReadExactError, Write};

fn first_four(cx: &ThreadCx, line: &mut Uart) -> Result<[u8; 4], ReadExactError<UartError>> {
    let mut line = line.in_thread(cx, Duration::from_millis(200));
    line.write_all(b"VERSION\r\n")?;
    let mut first = [0; 4];
    line.read_exact(&mut first)?;
    Ok(first)
}
```

**The limit is for each single `read`, `write` and `flush`, and not for the whole.** `read_exact` and `write_all` make as many of these calls as they need:

- `read_exact` can take the limit for each part of the answer. A device that sends one byte every 150 ms needs 600 ms for the four bytes here, without an error.
- If `read_exact` fails, **the bytes that it had already are gone**, and the error does not say how many. The next read starts in the middle of the answer.
- `write_all` fails only if the hardware has no room for even one byte at the end of the limit. The error does not say how much was sent.
- `flush` has to wait for up to 127 bytes. That is 133 ms at 9600 baud, and 4.3 seconds at 300 baud. So it needs a limit that fits the speed.

For an answer that has to come in time, use `Uart::read` with one deadline, as [above](#in-a-program). Your buffer then holds what has come so far.

The traits are those of `embedded-io` 0.7.

## What it costs

A program whose board file names no serial line holds none of this code. The buffer takes 0.7 KiB of RAM for each port that the board file names, and the code that has to be in RAM takes a few KiB more. Each port takes one of the three interrupt lines of level 2.

[Devices in detail](reference/devices.md) has every call.
