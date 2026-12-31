---
description: Install, connect, calibrate and use the measurement of a voltage, such as of a battery.
branch: main
code:
  - crates/auris/src/wiring.rs
  - tools/board/src/drivers.rs
  - drivers/adc-voltage/src/lib.rs
---

# Voltage

Measures a voltage, such as that of a battery, on a pin or behind two resistors. **The pin must never get more than 3.3 V.**

|  |  |
|---|---|
| Package | `auris-adc-voltage` |
| In the program | [`VoltageInput`](../reference/devices/voltage.md) |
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

Resistors and ADC can both be several percent off. [A voltage](../../boards/board-files.md#a-voltage) shows how to correct that for one board with a multimeter.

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

**This driver was not tried with a real part yet.** Nobody has measured how exact it is. [Testing](../testing/index.md#how-the-drivers-were-tested) says what was tested.

## Without a board file

The package itself knows no chip and no kernel, so other Rust programs and [drivers of your own](../create.md) can use it too. `P` is any pin, `B` any bus and `T` the clock.

::api-inside drivers/adc-voltage/src/lib.rs Scale
- new.upper_ohms: From the voltage to the pin.
- new.lower_ohms: From the pin to ground.
- new.calibration: Two points, or `None`.
- measure.read: Reads the pin once, in millivolts.
- measure.returns: The voltage, or the first error of `read`.
- voltage.sum: All readings added up.

::api-inside drivers/adc-voltage/src/lib.rs Point

::api-inside drivers/adc-voltage/src/lib.rs READINGS
