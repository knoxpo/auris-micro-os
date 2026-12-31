# Light

An LED on a pin, on or off. It is off at the start and after a panic. For a brightness, use [a light with a brightness](/docs/drivers/catalog/pwm-led.md).

|  |  |
|---|---|
| Package | `auris-gpio-led` |
| In the program | [`Light`](/docs/drivers/reference/devices/light.md) |
| Provides | `light.v1` |
| Connected by | One output pin |
| Memory | 32 bytes of stack, no heap |

## 1. Install

**There is nothing to install.** `auris-gpio-led` comes with Auris, so every project of `auris new` has it. The entry in the board file switches it on, and a program without such an entry does not carry its code. `auris add auris-gpio-led` is not needed.

## 2. Connect

| The part | The ESP32 |
|---|---|
| The long leg of the LED, behind a resistor of 330 Ohm | GPIO23 |
| The short leg | GND |

Only a resistor on the board keeps the light off while the chip resets: 10 kOhm from the pin to GND. Do not connect a lamp, a motor or a relay to the pin itself. A pin drives only an LED.

## 3. Configure

Add this to the board file of your project, which is the one in `boards/`:

```toml
[devices.light]
driver = "auris-gpio-led"
bind = { output = 23 }
```

| Setting | Values | Without it |
|---|---|---|
| `active_low` | `true`: on means low | `false` |
| `in_sleep` | `"off"` or `"keep"`, for [deep sleep](/docs/sdk/sleep.md#outputs) | `"off"` |

If the LED is between 3.3 V and the pin, it needs `active_low = true`.

Then check it. This needs no board:

```bash
auris board check
```

## 4. Use it

A whole `src/main.rs`:

```rust
#![no_std]
#![no_main]

use auris::{Duration, ThreadCx};

auris::board!();

#[auris::main(priority = 5, stack = 4096)]
fn main(cx: ThreadCx) -> ! {
    let mut board = board::Board::take().expect("only this thread takes the board");
    loop {
        board.light.set(true);
        cx.sleep(Duration::from_millis(500));
        board.light.set(false);
        cx.sleep(Duration::from_millis(500));
    }
}
```

```bash
auris flash --monitor
```

The light blinks once each second. A program for any light uses `board.light.in_thread(&cx)` with the trait [`light::v1::Light`](/docs/drivers/reference/device-classes/light.md).

## If it does not work

| What you see | What to look at |
|---|---|
| On and off are swapped | `active_low` |
| It never lights | The LED is the wrong way round |
| `HW-001` | The pin is only an input, such as 34 to 39 |
| `HW-003` | Another device or the console has this pin already |
| `HW-101` | The pin decides how the chip starts. Better take another one |

## Before you rely on it

**This driver was not tried with a real part yet.** [Testing](/docs/drivers/testing.md#how-the-drivers-were-tested) says what was tested.

## Without a board file

The package itself knows no chip and no kernel, so other Rust programs and [drivers of your own](/docs/drivers/create.md) can use it too. `P` is any pin, `B` any bus and `T` the clock.

## `Led`

```rust
pub struct Led<P> { /* private */ }
```

A light on a pin, on or off.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/drivers/gpio-led/src/lib.rs#L9)

### `Led::new`

```rust
pub fn new(output: P, active_low: bool) -> Result<Self, P::Error>
```

Switches it off. `active_low` if on means low.

**Parameters**

| Name | Type | What it is |
|---|---|---|
| `output` | `P` | The pin. |
| `active_low` | `bool` | Whether on means low. |

**Returns** `Result<Self, P::Error>`

The light, or the error of the pin.

### `Led::set`

```rust
pub fn set(&mut self, on: bool) -> Result<(), P::Error>
```

Switches the pin.

**Parameters**

| Name | Type | What it is |
|---|---|---|
| `on` | `bool` | `true` for on, `false` for off. |

**Returns** `Result<(), P::Error>`

The error of the pin, if it has one.

### `Led::is_on`

```rust
pub fn is_on(&self) -> bool
```

What the last `set` without an error did. Nothing measures the light itself.
