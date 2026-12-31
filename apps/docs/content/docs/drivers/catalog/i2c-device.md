---
description: Connect a part without a driver in Auris to an I2C bus, and use it with any crate for embedded-hal.
branch: main
code:
  - ports/esp32/kernel/src/i2c.rs
  - tools/board/src/drivers.rs
---

# Any other device on I2C

Stands for any part on I2C that has no driver here. The board file knows the bus and the address, and your program brings the driver, such as a crate from crates.io.

|  |  |
|---|---|
| Package | `auris-i2c-device` |
| In the program | [`I2cDevice`](../reference/devices/i2c.md) |
| Connected by | I2C |
| Gives | The trait `I2c` of `embedded-hal` 1.0 |

## 1. Install

**There is nothing to install.** `auris-i2c-device` comes with Auris, so every project of `auris new` has it. The entry in the board file switches it on, and a program without such an entry does not carry its code. `auris add auris-i2c-device` is not needed.

## 2. Connect

| The part | The ESP32 |
|---|---|
| VCC or VIN | 3.3 V |
| GND | GND |
| SDA | GPIO21, and a resistor of 4.7 kOhm to 3.3 V |
| SCL | GPIO22, and a resistor of 4.7 kOhm to 3.3 V |

Many modules have these resistors already. Then write their value into `pull_up_ohms`, and add none. SDA and SCL can be [any other free pins](../../boards/checks.md#pins-of-the-esp32-wroom-32) that can be outputs. Several parts can share the two lines, if their addresses differ.

## 3. Configure

Add this to the board file of your project, which is the one in `boards/`:

```toml
[buses.i2c0]
type = "i2c"
bind = { sda = 21, scl = 22 }
frequency_hz = 100000
pull_up_ohms = 4700             # the resistors from SDA and SCL to 3.3 V

[devices.clock]
driver = "auris-i2c-device"
bind = { bus = "i2c0" }
address = 0x68
```

| Setting | Values | Without it |
|---|---|---|
| `address` | `0x08` to `0x77`, with 7 bits. Some datasheets print twice the number | Is an error |

Then check it. This needs no board:

```bash
auris board check
```

## 4. Use it

A whole `src/main.rs`:

```rust
#![no_std]
#![no_main]

use auris::{Duration, ThreadCx, embedded_hal::i2c::I2c, println};

auris::board!();

#[auris::main(priority = 5, stack = 4096)]
fn main(cx: ThreadCx) -> ! {
    let board = board::Board::take().expect("only this thread takes the board");
    let mut i2c = board.clock.bus.in_thread(&cx);
    loop {
        let mut answer = [0];
        match i2c.write_read(board.clock.address, &[0x00], &mut answer) {
            Ok(()) => println!("register 0 holds {:#04x}", answer[0]),
            Err(error) => println!("no answer: {error:?}"),
        }
        cx.sleep(Duration::from_millis(1000));
    }
}
```

```bash
auris flash --monitor
```

It prints what the first register of the part holds. To use a crate instead, add it with `auris add <name>`, and give it `board.clock.bus.in_thread(&cx)` and the address. [A crate that does not know Auris](../use-a-driver.md#a-crate-that-does-not-know-auris) shows it.

## If it does not work

| What you see | What to look at |
|---|---|
| `NoDevice` | Power, SDA and SCL swapped, or the address |
| `Refused` | The part does not know this register or command |
| `ClockStuck`, `DataStuck` | The resistors are missing, or a part holds the line. Take the parts off one by one |
| `HW-004` | Two devices have the same address on this bus |
| `HW-103` | `pull_up_ohms` is missing |

## Before you rely on it

**This driver was not tried with a real part yet.** [Testing](../testing/index.md#how-the-drivers-were-tested) says what was tested.
