# Voltage

Measures a voltage, such as that of a battery, on a pin or behind two resistors. **The pin must never get more than 3.3 V.**

|  |  |
|---|---|
| Package | `auris-adc-voltage` |
| In the program | [`VoltageInput`](/docs/drivers/reference/devices/voltage.md) |
| Connected by | One pin of ADC1: 32 to 36 or 39 |
| Measures | 0.15 to about 2.2 V at the pin |
| Memory | 160 bytes of stack, no heap |

## 1. Install

**There is nothing to install.** `auris-adc-voltage` comes with Auris, so every project of `auris new` has it. The entry in the board file switches it on, and a program without such an entry does not carry its code. `auris add auris-adc-voltage` is not needed.

## 2. Connect

| The part | The ESP32 |
|---|---|
| Plus of the battery, behind 100 kOhm | GPIO34 |
| GPIO34, behind another 100 kOhm | GND |
| Minus of the battery | GND |

The two resistors halve the voltage: 4.2 V become 2.1 V. Put 100 nF from the pin to GND too, because such large resistors charge the ADC slowly. For a higher voltage, take a larger resistor between the voltage and the pin, and work out first that the pin stays below 2.2 V.

## 3. Configure

Add this to the board file of your project, which is the one in `boards/`:

```toml
[devices.battery]
driver = "auris-adc-voltage"
bind = { input = 34 }
upper_ohms = 100000             # from the voltage to the pin
lower_ohms = 100000             # from the pin to GND
```

| Setting | Values | Without it |
|---|---|---|
| `upper_ohms` | Up to 10,000,000. From the voltage to the pin | No resistors |
| `lower_ohms` | Up to 10,000,000. From the pin to GND | No resistors |
| `calibration` | The path of a file, such as `"boards/calibration.toml"` | Not calibrated |

Resistors and ADC can both be several percent off. [A voltage](/docs/boards/board-files.md#a-voltage) shows how to correct that for one board with a multimeter.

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
        match board.battery.measure(&cx) {
            Ok(reading) => println!("{} mV", reading.value.millivolts),
            Err(error) => println!("no voltage: {error:?}"),
        }
        cx.sleep(Duration::from_millis(1000));
    }
}
```

```bash
auris flash --monitor
```

It prints the voltage of the battery, and not that of the pin. It is the average of 16 readings. It does not say how full the battery is.

## If it does not work

| What you see | What to look at |
|---|---|
| `TooLow` | Nothing is connected, or the pin gets less than 0.15 V |
| `TooHigh` | The pin gets more than it can measure. Disconnect it, and check the resistors |
| A wrong value | The two resistors are swapped in the board file, or there is no calibration |
| `HW-005` | The pin is on ADC2. Take 32 to 36 or 39 |
| `HW-007` | The pin has no ADC |

## Before you rely on it

**This driver was not tried with a real part yet.** Nobody has measured how exact it is. [Testing](/docs/drivers/testing.md#how-the-drivers-were-tested) says what was tested.

## Without a board file

The package itself knows no chip and no kernel, so other Rust programs and [drivers of your own](/docs/drivers/create.md) can use it too. `P` is any pin, `B` any bus and `T` the clock.

## `Scale`

```rust
pub struct Scale { /* private */ }
```

How the voltage on the pin becomes the one that is wanted.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/drivers/adc-voltage/src/lib.rs#L25)

### `Scale::new`

```rust
pub const fn new(upper_ohms: u32, lower_ohms: u32, calibration: Option<[Point; 2]>) -> Self
```

The resistor from the voltage to the pin, the one from the pin to ground, and two points of
a calibration, the lower one first. Without resistors, `upper_ohms` is 0 and `lower_ohms` is
anything else.

**Panics.** If `lower_ohms` is 0, or the reported voltages of the calibration do not rise.

**Parameters**

| Name | Type | What it is |
|---|---|---|
| `upper_ohms` | `u32` | From the voltage to the pin. |
| `lower_ohms` | `u32` | From the pin to ground. |
| `calibration` | `Option<[Point; 2]>` | Two points, or `None`. |

### `Scale::measure`

```rust
pub fn measure<E>(&self, mut read: impl FnMut() -> Result<u16, E>) -> Result<Voltage, E>
```

Takes the average of several readings of the pin in millivolts. One that fails ends it with
that error, because an average of the others could be wrong.

**Parameters**

| Name | Type | What it is |
|---|---|---|
| `read` | `impl FnMut() -> Result<u16, E>` | Reads the pin once, in millivolts. |

**Returns** `Result<Voltage, E>`

The voltage, or the first error of `read`.

### `Scale::voltage`

```rust
pub const fn voltage(&self, sum: u64) -> Voltage
```

`sum` is that of `READINGS` readings in millivolts.

**Parameters**

| Name | Type | What it is |
|---|---|---|
| `sum` | `u64` | All readings added up. |

## `Point`

```rust
pub type Point = (u32, u32);
```

In millivolts: what a program reported without a calibration, and what was really there.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/drivers/adc-voltage/src/lib.rs#L13)

## `READINGS`

```rust
pub const READINGS: u32 = 16;
```

How often `Scale::measure` reads the pin.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/drivers/adc-voltage/src/lib.rs#L10)
