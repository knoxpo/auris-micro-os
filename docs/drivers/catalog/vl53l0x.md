# Distance sensor VL53L0X

The sensor from ST measures with a laser how far away something is. You get a distance or the reason why there is none, and never a number that stands for "nothing".

|  |  |
|---|---|
| Package | `auris-vl53l0x` |
| In the program | [`DistanceSensor`](/docs/drivers/reference/devices/distance.md) |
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

Many modules have these resistors already. Then write their value into `pull_up_ohms`, and add none. SDA and SCL can be [any other free pins](/docs/boards/checks.md#pins-of-the-esp32-wroom-32) that can be outputs. Several parts can share the two lines, if their addresses differ. Two of these sensors cannot be on one bus, because both have the address `0x29`. The driver does not use the other pins of the module.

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

**This driver was not tried with a real part yet.** [Testing](/docs/drivers/testing.md#how-the-drivers-were-tested) says what was tested.

## Without a board file

The package itself knows no chip and no kernel, so other Rust programs and [drivers of your own](/docs/drivers/create.md) can use it too. `P` is any pin, `B` any bus and `T` the clock.

## `Vl53l0x`

```rust
pub struct Vl53l0x<B> { /* private */ }
```

The distance sensor on an I2C bus.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/drivers/vl53l0x/src/lib.rs#L92)

### `Vl53l0x::new`

```rust
pub const fn new(bus: B) -> Self
```

Does nothing on the bus yet.

**Parameters**

| Name | Type | What it is |
|---|---|---|
| `bus` | `B` | The bus. The address is always `ADDRESS`. |

### `Vl53l0x::measure`

```rust
pub fn measure(&mut self, delay: &mut impl DelayNs) -> Result<Distance, Error<B::Error>>
```

Measures once, and takes about 40 ms. Waits half a second at most, and whatever `bus` allows
for each transfer. It asks for everything again each time, so a sensor that lost its power or
was plugged in later works at the next call.

**Parameters**

| Name | Type | What it is |
|---|---|---|
| `delay` | `&mut impl DelayNs` | Waits between the steps. |

**Returns** `Result<Distance, Error<B::Error>>`

The distance, or why there is none.

## `Error`

```rust
pub enum Error<E> {
    Bus(E),
    WrongModel(u8),
    NotReady,
    Timeout,
    NoDistance(Reason),
}
```

Why there is no distance.

**Variants**

| Name | What it is |
|---|---|
| `Bus` | The bus failed, or nothing answered at the address. |
| `WrongModel` | Something else has the address. This is what it says it is. |
| `NotReady` | It does not take its last result back, so a new one could not be told from it. |
| `Timeout` | It started and did not finish within half a second. |
| `NoDistance` | It measured, and got no distance. |

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/drivers/vl53l0x/src/lib.rs#L65)

## `ADDRESS`

```rust
pub const ADDRESS: u8 = 0x29;
```

The sensor has this address after each reset. This driver does not change it.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/drivers/vl53l0x/src/lib.rs#L30)
