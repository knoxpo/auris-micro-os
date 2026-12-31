# Light with a brightness

An LED with a brightness. The pin switches so fast that the eye sees only how long it is on.

|  |  |
|---|---|
| Package | `auris-pwm-led` |
| In the program | The traits [`Light` and `Dim`](/docs/drivers/reference/device-classes/light.md) |
| Provides | `light.v1`, `light.dim.v1` |
| Connected by | One PWM output |
| Memory | 32 bytes of stack, no heap |

## 1. Install

This package is not part of a new project, so add it. The tag is the version of Auris that your project uses, as `auris --version` shows it:

```bash
auris add auris-pwm-led --git https://github.com/knoxpo/auris-micro-os --tag v0.1.0-preview.1
```

Check that it is there:

```bash
grep auris-pwm-led Cargo.toml
```

It is not in a marketplace yet, so `auris add auris-pwm-led` without `--git` ends with an error today. [auris add](/docs/cli/add.md) shows what the command asks and changes.

## 2. Connect

| The part | The ESP32 |
|---|---|
| The long leg of the LED, behind a resistor of 330 Ohm | GPIO13 |
| The short leg | GND |

Put 10 kOhm from the pin to GND, so that the light stays off while the chip resets.

## 3. Configure

Add this to the board file of your project, which is the one in `boards/`:

```toml
[devices.lamp]
class = "light.dim.v1"
driver = "auris-pwm-led"
bind = { output = 13 }
frequency_hz = 1000
```

| Setting | Values | Without it |
|---|---|---|
| `class` | `"light.v1"` or `"light.dim.v1"`. What the program may use | Everything that the driver has |
| `frequency_hz` | 10 to 40,000. Below about 100, the eye sees it flicker | Is an error |
| `active_low` | `true`: on means low | `false` |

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
        light::v1::{Brightness, Dim, Light},
        wait,
    },
};

auris::board!();

#[auris::main(priority = 5, stack = 4096)]
fn main(cx: ThreadCx) -> ! {
    let mut board = board::Board::take().expect("only this thread takes the board");
    let mut lamp = board.lamp.in_thread(&cx);
    if let Err(error) = wait(lamp.turn(true)) {
        println!("no light: {error:?}");
    }
    loop {
        for percent in [5, 20, 50, 100] {
            if let Err(error) = wait(lamp.set_brightness(Brightness::percent(percent))) {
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

The light gets brighter in four steps. `set_brightness` does not turn it on, so `turn(true)` comes first. To the eye, half of the light looks much brighter than half.

## If it does not work

| What you see | What to look at |
|---|---|
| `the project has no driver auris-pwm-led` | Step 1 is missing |
| It stays dark | `turn(true)` is missing |
| Bright and dark are swapped | `active_low` |
| `HW-010` | There are only 8 PWM outputs, with 4 different frequencies |
| `HW-001` | The pin is only an input, such as 34 to 39 |
| `HW-003` | Another device or the console has this pin already |

## Before you rely on it

**This driver was not tried with a real part yet.** [Testing](/docs/drivers/testing.md#how-the-drivers-were-tested) says what was tested.

## Without a board file

The package itself knows no chip and no kernel, so other Rust programs and [drivers of your own](/docs/drivers/create.md) can use it too. `P` is any pin, `B` any bus and `T` the clock.

## `PwmLed`

```rust
pub struct PwmLed<P, T> { /* private */ }
```

A light on the PWM output `P`. `T` is the clock that every driver gets, and this one needs none.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/drivers/pwm-led/src/lib.rs#L29)

### `PwmLed::new`

```rust
pub fn new(bind: Bind<P>, _clock: T, _options: Options) -> Self
```

Leaves the output as it is.

**Parameters**

| Name | Type | What it is |
|---|---|---|
| `bind` | `Bind<P>` | The output. |
| `clock` | `T` | Is not used. |
| `options` | `Options` | There are none. |

## `Bind`

```rust
pub struct Bind<P> {
    pub output: P,
}
```

What it is connected to.

**Fields**

| Name | Type | What it is |
|---|---|---|
| `output` | `P` | Its light is the brighter the longer the output is on. |

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/drivers/pwm-led/src/lib.rs#L18)

## `Options`

```rust
pub struct Options {}
```

It has none.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/drivers/pwm-led/src/lib.rs#L25)
