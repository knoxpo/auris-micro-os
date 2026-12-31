---
description: Connect a part without a driver in Auris to an SPI bus, and use it with any crate for embedded-hal.
branch: main
code:
  - ports/esp32/kernel/src/spi.rs
  - tools/board/src/drivers.rs
---

# Any other device on SPI

Stands for any part on SPI, such as a display or a flash chip. The board file knows the pins and the speed, and your program brings the driver.

|  |  |
|---|---|
| Package | `auris-spi-device` |
| In the program | [`SpiDevice`](../reference/devices/spi.md) |
| Connected by | SPI |
| Gives | The trait `SpiDevice` of `embedded-hal` 1.0 |

## 1. Install

**There is nothing to install.** `auris-spi-device` comes with Auris, so every project of `auris new` has it. The entry in the board file switches it on, and a program without such an entry does not carry its code. `auris add auris-spi-device` is not needed.

## 2. Connect

| The part | The ESP32 |
|---|---|
| VCC | 3.3 V |
| GND | GND |
| SCK or CLK | GPIO18 |
| MOSI, DI or SDI | GPIO23 |
| MISO, DO or SDO | GPIO19 |
| CS | GPIO21, and a resistor of 10 kOhm to 3.3 V |

The resistor keeps the part quiet while the chip resets. Several parts can share SCK, MOSI and MISO, and each has its own CS.

## 3. Configure

Add this to the board file of your project, which is the one in `boards/`:

```toml
[buses.spi2]
type = "spi"
bind = { sck = 18, mosi = 23, miso = 19 }

[devices.memory]
driver = "auris-spi-device"
bind = { bus = "spi2", cs = 21 }
frequency_hz = 1000000
mode = 0
```

| Setting | Values | Without it |
|---|---|---|
| `frequency_hz` | 100,000 to 10,000,000. The clock is never faster | Is an error |
| `mode` | 0 to 3, as the datasheet of the part says | 0 |

`mosi` or `miso` can be left out if the part does not have it.

Then check it. This needs no board:

```bash
auris board check
```

## 4. Use it

A whole `src/main.rs`:

```rust
#![no_std]
#![no_main]

use auris::{Duration, ThreadCx, embedded_hal::spi::SpiDevice, println};

auris::board!();

#[auris::main(priority = 5, stack = 4096)]
fn main(cx: ThreadCx) -> ! {
    let mut board = board::Board::take().expect("only this thread takes the board");
    let mut spi = board.memory.in_thread(&cx);
    loop {
        let mut answer = [0; 4];
        match spi.transfer(&mut answer, &[0x9F]) {
            Ok(()) => println!("{answer:02x?}"),
            Err(error) => println!("no answer: {error:?}"),
        }
        cx.sleep(Duration::from_millis(1000));
    }
}
```

```bash
auris flash --monitor
```

This asks a flash chip who it is. To use a crate instead, add it with `auris add <name>`, and give it `board.memory.in_thread(&cx)`.

## If it does not work

| What you see | What to look at |
|---|---|
| Only `ff` or `00` | SPI cannot notice that a part is missing. Check power, CS and MISO |
| Numbers that make no sense | `mode`, or a lower `frequency_hz` for long wires |
| `Stuck` | The controller hung. It is reset, and the next call starts anew |
| `HW-001` | The pin is only an input, such as 34 to 39 |
| `HW-003` | Another device or the console has this pin already |

## Before you rely on it

**This driver was not tried with a real part yet.** [Testing](../testing/index.md#how-the-drivers-were-tested) says what was tested.
