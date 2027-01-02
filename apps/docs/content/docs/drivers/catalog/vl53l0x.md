---
description: Install, connect and use the distance sensor VL53L0X on I2C.
branch: main
code:
  - crates/auris/src/wiring.rs
  - tools/board/src/drivers.rs
  - drivers/vl53l0x/src/lib.rs
---

# Distance sensor VL53L0X

The sensor from ST measures with a laser how far away something is. You get a distance or the reason why there is none, and never a number that stands for "nothing".

|  |  |
|---|---|
| Package | `auris-vl53l0x` |
| In the program | [`DistanceSensor`](../reference/devices/distance.md) |
| Provides | [`sensor.distance.v1`](../reference/device-classes/distance.md), with `in_thread` |
| Connected by | I2C, at `0x29` |
| Takes | About 40 ms for a value. The thread sleeps meanwhile |
| Memory | 208 bytes of stack and 12 for an answer, no heap |

## 1. Install

**There is nothing to install.** `auris-vl53l0x` comes with Auris, so every project of `auris new` has it. The entry in the board file switches it on, and a program without such an entry does not carry its code. `auris add auris-vl53l0x` is not needed.

## 2. Connect

| The part | The ESP32 |
|---|---|
| VCC or VIN | 3.3 V |
| GND | GND |
| SDA | GPIO21, and a resistor of 4.7 kOhm to 3.3 V |
| SCL | GPIO22, and a resistor of 4.7 kOhm to 3.3 V |

Many modules have these resistors already. Then write their value into `pull_up_ohms`, and add none. SDA and SCL can be [any other free pins](../../boards/checks.md#pins-of-the-esp32-wroom-32) that can be outputs. Several parts can share the two lines, if their addresses differ. Two of these sensors cannot be on one bus, because both have the address `0x29`. The driver does not use the other pins of the module.

## 3. Configure

Add this to the board file of your project, which is the one in `boards/`:

```toml
[buses.i2c0]
type = "i2c"
bind = { sda = 21, scl = 22 }
frequency_hz = 100000
pull_up_ohms = 4700             # the resistors from SDA and SCL to 3.3 V

[devices.distance]
driver = "auris-vl53l0x"
bind = { bus = "i2c0" }
address = 0x29
```

| Setting | Values | Without it |
|---|---|---|
| `address` | `0x29`, the only one | Is an error |

Then check it. This needs no board:

```bash
auris board check
```

## 4. Use it

A whole `src/main.rs`:

```rust
#![no_std]
#![no_main]

use auris::{Duration, ThreadCx, println};

auris::board!();

#[auris::main(priority = 5, stack = 4096)]
fn main(cx: ThreadCx) -> ! {
    let mut board = board::Board::take().expect("only this thread takes the board");
    loop {
        match board.distance.measure(&cx) {
            Ok(reading) => println!("{} mm", reading.value.millimeters),
            Err(error) => println!("no distance: {error:?}"),
        }
        cx.sleep(Duration::from_millis(1000));
    }
}
```

```bash
auris flash --monitor
```

It prints a distance in millimetres each second. `reading.at` says when it was measured, and `reading.value.signal` how much light came back. **The range and accuracy of the datasheet are not promised,** because the driver leaves out settings that ST does not explain. Compare it with a ruler.

## If it does not work

| What you see | What to look at |
|---|---|
| `Bus` | Power, SDA and SCL swapped, or no resistors |
| `WrongModel` | Another part has the address `0x29` |
| `NotReady` or `Timeout` | The sensor stopped halfway. The next call starts from the beginning. If it stays so, please report it, because no real sensor was tried |
| `NoDistance(WeakSignal)` | Nothing is there, it is too far away, or it is too dark a surface |
| `NoDistance(TooClose)` | Move it farther away |
| `HW-008` with the address | The part cannot have this address |
| `HW-103` | `pull_up_ohms` is missing |

## Before you rely on it

**This driver was not tried with a real part yet.** [Testing](../testing/index.md#how-the-drivers-were-tested) says what was tested.

## Without a board file

The package itself knows no chip and no kernel, so other Rust programs and [drivers of your own](../create.md) can use it too. `P` is any pin, `B` any bus and `T` the clock.

::api-inside drivers/vl53l0x/src/lib.rs Vl53l0x
- Vl53l0x: The distance sensor on an I2C bus.
- new.bus: The bus. The address is always `ADDRESS`.
- measure.delay: Waits between the steps.
- measure.returns: The distance, or why there is none.

::api-inside drivers/vl53l0x/src/lib.rs Error
- Error: Why there is no distance.

::api-inside drivers/vl53l0x/src/lib.rs ADDRESS
