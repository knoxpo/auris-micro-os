# Temperature and humidity sensor SHT3x

Temperature and humidity from the sensors SHT30, SHT31 and SHT35 of Sensirion. The driver is [in C](/docs/drivers/c-drivers.md), with an adapter in Rust. **C code shares the memory of the firmware and can corrupt it.**

|  |  |
|---|---|
| Package | `auris-sht3x` |
| In the program | `Sht3x`, which the program makes itself |
| Connected by | I2C, at `0x44` or `0x45` |
| Takes | About 17 ms for both values. The thread sleeps meanwhile |
| Memory | 176 bytes of stack and 6 for an answer, no heap |
| Works on | `esp32` |

## 1. Install

This package is not part of a new project, so add it. The tag is the version of Auris that your project uses, as `auris --version` shows it:

```bash
auris add auris-sht3x --git https://github.com/knoxpo/auris-micro-os --tag v0.1.0-preview.1
```

The package compiles C with a build script, which runs on your computer. So `auris add` asks, and its first answer is no. In a script, where nobody can answer, `--allow-build-scripts` says yes:

```bash
auris add auris-sht3x --git https://github.com/knoxpo/auris-micro-os --tag v0.1.0-preview.1 --allow-build-scripts
```

Check that it is there:

```bash
grep auris-sht3x Cargo.toml
```

It is not in a marketplace yet, so `auris add auris-sht3x` without `--git` ends with an error today. [auris add](/docs/cli/add.md) shows what the command asks and changes.

## 2. Connect

| The part | The ESP32 |
|---|---|
| VCC or VIN | 3.3 V |
| GND | GND |
| SDA | GPIO21, and a resistor of 4.7 kOhm to 3.3 V |
| SCL | GPIO22, and a resistor of 4.7 kOhm to 3.3 V |
| ADDR | GND for the address `0x44`, 3.3 V for `0x45` |

Many modules have these resistors already. Then write their value into `pull_up_ohms`, and add none. SDA and SCL can be [any other free pins](/docs/boards/checks.md#pins-of-the-esp32-wroom-32) that can be outputs. Several parts can share the two lines, if their addresses differ.

## 3. Configure

Add this to the board file of your project, which is the one in `boards/`:

```toml
[buses.i2c0]
type = "i2c"
bind = { sda = 21, scl = 22 }
frequency_hz = 100000
pull_up_ohms = 4700             # the resistors from SDA and SCL to 3.3 V

[devices.climate]
driver = "auris-i2c-device"
bind = { bus = "i2c0" }
address = 0x44
```

| Setting | Values | Without it |
|---|---|---|
| `address` | `0x44` or `0x45`. The build accepts others too, and the driver then says `WrongAddress` | Is an error |

A board file cannot name this driver itself yet. So it names [any device on I2C](/docs/drivers/catalog/i2c-device.md), and the program brings the driver.

Then check it. This needs no board:

```bash
auris board check
```

## 4. Use it

A whole `src/main.rs`:

```rust
#![no_std]
#![no_main]

use auris::{Duration, ThreadCx, println, wiring::ThreadClock};
use auris_sht3x::Sht3x;

auris::board!();

#[auris::main(priority = 5, stack = 4096)]
fn main(cx: ThreadCx) -> ! {
    let board = board::Board::take().expect("only this thread takes the board");
    let mut clock = ThreadClock::new(&cx);
    let mut climate = Sht3x::new(board.climate.bus.in_thread(&cx), board.climate.address);
    loop {
        match climate.measure(&mut clock) {
            Ok(reading) => println!(
                "{} thousandths of a degree, {} thousandths of a percent",
                reading.millicelsius, reading.millipercent
            ),
            Err(error) => println!("no reading: {error:?}"),
        }
        cx.sleep(Duration::from_millis(1000));
    }
}
```

```bash
auris flash --monitor
```

21500 means 21.5 degrees, and 45000 means 45 % of relative humidity.

## If it does not work

| What you see | What to look at |
|---|---|
| `unresolved import auris_sht3x` | Step 1 is missing |
| `nothing was added, because packages run code` | Answer yes, or use `--allow-build-scripts` |
| `Bus` | Power, SDA and SCL swapped, or ADDR does not fit `address` |
| `WrongAddress` | `address` is neither `0x44` nor `0x45` |
| `Checksum` | The answer was damaged. Check the resistors and the length of the wire |
| The C compiler is missing | Run `auris setup` |
| `HW-103` | `pull_up_ohms` is missing |

## Before you rely on it

**This driver was not tried with a real part yet.** The numbers of the datasheet were written down from memory, so compare them before a program relies on it. [Testing](/docs/drivers/testing.md#how-the-drivers-were-tested) says what was tested.

## Without a board file

The package itself knows no chip and no kernel, so other Rust programs and [drivers of your own](/docs/drivers/create.md) can use it too. `P` is any pin, `B` any bus and `T` the clock.

## `Sht3x`

```rust
pub struct Sht3x<B> { /* private */ }
```

The sensor on any I2C bus.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/examples/packages/sht3x/src/lib.rs#L47)

### `Sht3x::new`

```rust
pub const fn new(bus: B, address: u8) -> Self
```

Does nothing on the bus yet.

**Parameters**

| Name | Type | What it is |
|---|---|---|
| `bus` | `B` | The bus. |
| `address` | `u8` | `ADDRESS` or `OTHER_ADDRESS`. |

### `Sht3x::measure`

```rust
pub fn measure(&mut self, delay: &mut impl DelayNs) -> Result<Reading, Error<B::Error>>
```

Measures once, and takes about 17 ms and whatever `bus` allows for the two transfers. A sensor
that lost its power or was plugged in later works at the next call.

**Parameters**

| Name | Type | What it is |
|---|---|---|
| `delay` | `&mut impl DelayNs` | Waits while the sensor measures. In a thread, this is `ThreadClock`. |

**Returns** `Result<Reading, Error<B::Error>>`

Both values, or why there are none.

## `Reading`

```rust
pub struct Reading {
    pub millicelsius: i32,
    pub millipercent: u32,
}
```

What the sensor measured.

**Fields**

| Name | Type | What it is |
|---|---|---|
| `millicelsius` | `i32` | Thousandths of a degree Celsius. |
| `millipercent` | `u32` | Relative humidity in thousandths of a percent. |

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/examples/packages/sht3x/src/lib.rs#L27)

## `Error`

```rust
pub enum Error<E> {
    Bus(E),
    Checksum,
    WrongAddress(u8),
    Driver(i32),
}
```

Why there is no value.

**Variants**

| Name | What it is |
|---|---|
| `Bus` | The bus failed, or nothing answered at the address. |
| `Checksum` | The answer was damaged on the way, so there is no number. |
| `WrongAddress` | The sensor cannot have this address. |
| `Driver` | The C code broke the rules between it and this adapter, and returned this status. That is a mistake in the driver, and the memory of the program may be damaged. |

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/examples/packages/sht3x/src/lib.rs#L35)

## `ADDRESS`

```rust
pub const ADDRESS: u8 = 0x44;
```

If the pin ADDR of the sensor is low.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/examples/packages/sht3x/src/lib.rs#L22)

## `OTHER_ADDRESS`

```rust
pub const OTHER_ADDRESS: u8 = 0x45;
```

If the pin ADDR of the sensor is high.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/examples/packages/sht3x/src/lib.rs#L24)
