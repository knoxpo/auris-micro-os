---
description: Install, connect and use an RGB light.
branch: main
code:
  - tools/board/src/check/outside.rs
  - drivers/rgb-led/src/lib.rs
---

# RGB light

An LED with a red, a green and a blue part, each on a pin of its own. Together they make every colour. The pins switch so fast that the eye sees only how long they are on.

|  |  |
|---|---|
| Package | `auris-rgb-led` |
| In the program | The traits [`Light`, `Dim` and `Color`](../reference/device-classes/light.md) |
| Provides | `light.v1`, `light.dim.v1`, `light.color.v1` |
| Connected by | Three PWM outputs |
| Memory | 80 bytes of stack, no heap |

## 1. Install

This package is not part of a new project, so add it. The tag is the version of Auris that your project uses, as `auris --version` shows it:

```bash
auris add auris-rgb-led --git https://github.com/knoxpo/auris-micro-os --tag v0.1.0-preview.2
```

Check that it is there:

```bash
grep auris-rgb-led Cargo.toml
```

It is not in a marketplace yet, so `auris add auris-rgb-led` without `--git` ends with an error today. [auris add](../../cli/add.md) shows what the command asks and changes.

## 2. Connect

| The part | The ESP32 |
|---|---|
| The red leg, behind a resistor of 330 Ohm | GPIO32 |
| The green leg, behind a resistor of 330 Ohm | GPIO33 |
| The blue leg, behind a resistor of 330 Ohm | GPIO27 |
| The longest leg, if all parts share minus | GND |

If the parts share plus, the longest leg goes to 3.3 V, and the board file needs `active_low = true`.

For parts that share minus, put 10 kOhm from each of the three pins to GND, so that the light stays off while the chip resets. For parts that share plus, put them to 3.3 V.

## 3. Configure

Add this to the board file of your project, which is the one in `boards/`:

```toml
[devices.mood]
class = "light.color.v1"
driver = "auris-rgb-led"
bind = { red = 32, green = 33, blue = 27 }
frequency_hz = 1000
```

| Setting | Values | Without it |
|---|---|---|
| `class` | `"light.v1"`, `"light.dim.v1"` or `"light.color.v1"`. What the place needs | Everything that the driver has |
| `frequency_hz` | 10 to 40,000, for all three. Below about 100, the eye sees it flicker | Is an error |
| `active_low` | `true`: on means low, for parts that share plus | `false` |

The driver has no options of its own.

Then check it. This needs no board:

```bash
auris board check
```

## 4. Use it

A whole `src/main.rs`:

```rust
#![no_std]
#![no_main]

use auris::{
    Duration, ThreadCx, println,
    device::{
        light::v1::{Brightness, Color, Dim, Light, Rgb},
        wait,
    },
};

auris::board!();

#[auris::main(priority = 5, stack = 4096)]
fn main(cx: ThreadCx) -> ! {
    let mut board = board::Board::take().expect("only this thread takes the board");
    let mut mood = board.mood.in_thread(&cx);
    let start = wait(mood.set_brightness(Brightness::percent(20))).and(wait(mood.turn(true)));
    if let Err(error) = start {
        println!("no light: {error:?}");
    }
    loop {
        for color in [Rgb::new(255, 0, 0), Rgb::new(0, 255, 0), Rgb::new(0, 0, 255), Rgb::WHITE] {
            if let Err(error) = wait(mood.set_color(color)) {
                println!("no light: {error:?}");
            }
            cx.sleep(Duration::from_millis(500));
        }
    }
}
```

```bash
auris flash --monitor
```

The light goes from red to green, blue and white. `set_color` and `set_brightness` do not turn it on, so `turn(true)` is needed once.

White is all three parts at their fullest. The parts of most LEDs are not equally bright, so it can look a little blue or red, and nothing here corrects that. The three pins change one after the other, so for a moment there can be a colour in between.

## If it does not work

| What you see | What to look at |
|---|---|
| `the project has no driver auris-rgb-led` | Step 1 is missing |
| It stays dark | `turn(true)` is missing |
| Bright and dark are swapped | `active_low` |
| A colour is wrong | Two pins are swapped in `bind` |
| `HW-010` | There are only 8 PWM outputs, with 4 different frequencies. This light takes 3 outputs and 1 frequency |
| `HW-001` | The pin is only an input, such as 34 to 39 |
| `HW-003` | Another device or the console has this pin already |

## Before you rely on it

**This driver was not tried with a real part yet.** [Testing](../testing/index.md#how-the-drivers-were-tested) says what was tested.

## Without a board file

The package itself knows no chip and no kernel, so other Rust programs and [drivers of your own](../create.md) can use it too. `R`, `G` and `B` are PWM outputs, and `T` is the clock.

::api-inside drivers/rgb-led/src/lib.rs RgbLed
- new.bind: The three outputs.
- new.clock: Is not used.
- new.options: There are none.

::api-inside drivers/rgb-led/src/lib.rs Bind

::api-inside drivers/rgb-led/src/lib.rs Options
