# Button

A push button on a pin. The driver takes the bouncing of the contact out, and reports when the button is pressed, held for long and let go.

|  |  |
|---|---|
| Package | `auris-gpio-button` |
| In the program | [`Button`](/docs/drivers/reference/devices/button.md) |
| Connected by | One input pin |
| Memory | 48 bytes of stack, no heap |

## 1. Install

**There is nothing to install.** `auris-gpio-button` comes with Auris, so every project of `auris new` has it. The entry in the board file switches it on, and a program without such an entry does not carry its code. `auris add auris-gpio-button` is not needed.

## 2. Connect

| The part | The ESP32 |
|---|---|
| One contact | GPIO32 |
| The other contact | GND |

No resistor is needed, because `pull = "up"` uses the one inside the chip. The pins 34, 35, 36 and 39 have none: there, put 10 kOhm from the pin to 3.3 V and leave `pull` out.

## 3. Configure

Add this to the board file of your project, which is the one in `boards/`:

```toml
[devices.bell]
driver = "auris-gpio-button"
bind = { input = 32 }
active_low = true               # pressed means low, because it connects to GND
pull = "up"
debounce_ms = 50
long_press_ms = 1000
```

| Setting | Values | Without it |
|---|---|---|
| `active_low` | `true`: pressed means low | `false` |
| `pull` | `"up"`, `"down"` or `"none"` | `"none"` |
| `debounce_ms` | 0 to 1000. How long the contact has to be steady | 50 |
| `long_press_ms` | 0 to 60,000. With 0, there is no long press | 1000 |
| `wake` | `true`: wakes the device from [deep sleep](/docs/sdk/sleep.md#what-wakes-it) | `false` |
| `edge_interrupt` | Is checked, but nothing uses it yet | `false` |

For a button between the pin and 3.3 V, use `pull = "down"` and leave `active_low` out.

Then check it. This needs no board:

```bash
auris board check
```

## 4. Use it

A whole `src/main.rs`:

```rust
#![no_std]
#![no_main]

use auris::{Deadline, ThreadCx, println, wiring::ButtonEvent};

auris::board!();

#[auris::main(priority = 5, stack = 4096)]
fn main(cx: ThreadCx) -> ! {
    let mut board = board::Board::take().expect("only this thread takes the board");
    loop {
        match board.bell.next(&cx, Deadline::NEVER) {
            Ok(ButtonEvent::Pressed) => println!("pressed"),
            Ok(ButtonEvent::LongPressed) => println!("still pressed"),
            Ok(ButtonEvent::Released) => println!("let go"),
            Err(_) => {}
        }
    }
}
```

```bash
auris flash --monitor
```

`next` sleeps until something happens. A thread with several buttons calls `poll` on each of them every 5 ms instead. [Buttons](/docs/sdk/devices.md#buttons) has more.

## If it does not work

| What you see | What to look at |
|---|---|
| Pressed and released are swapped | `active_low` |
| Presses come by themselves | `pull` is missing, or the wire is long |
| One press counts twice | Raise `debounce_ms` |
| Nothing after the start | A button that is held at the start does nothing until it was let go once |
| `HW-001` | A pull on a pin that has none |
| `HW-003` | Another device or the console has this pin already |

## Before you rely on it

**This driver was not tried with a real part yet.** [Testing](/docs/drivers/testing.md#how-the-drivers-were-tested) says what was tested.

## Without a board file

The package itself knows no chip and no kernel, so other Rust programs and [drivers of your own](/docs/drivers/create.md) can use it too. `P` is any pin, `B` any bus and `T` the clock.

## `Button`

```rust
pub struct Button<P> { /* private */ }
```

A button on a pin. It does not wait: call `poll` every few milliseconds with the time.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/drivers/gpio-button/src/lib.rs#L31)

### `Button::new`

```rust
pub const fn new(input: P, active_low: bool, debounce_ms: u32, long_press_ms: u32) -> Self
```

`active_low` if pressed means low. With `long_press_ms` 0, no press is a long one.

**Parameters**

| Name | Type | What it is |
|---|---|---|
| `input` | `P` | The pin. |
| `active_low` | `bool` | Whether pressed means low. |
| `debounce_ms` | `u32` | How long the pin has to be steady. |
| `long_press_ms` | `u32` | After how long a press is a long one. |

### `Button::poll`

```rust
pub fn poll(&mut self, now_us: u64) -> Result<Option<Event>, P::Error>
```

Looks at the pin. `now_us` is any clock in microseconds that never goes back.

**Parameters**

| Name | Type | What it is |
|---|---|---|
| `now_us` | `u64` | The time in microseconds. |

**Returns** `Result<Option<Event>, P::Error>`

What happened, `None` if nothing did, or the error of the pin.

### `Button::is_pressed`

```rust
pub fn is_pressed(&self) -> bool
```

As of the last `poll`, without the bouncing.

### `Button::is_at_rest`

```rust
pub fn is_at_rest(&self) -> bool
```

Free, and also at the last look. Nothing comes from `poll` until the pin changes, so
nobody has to look before that.

### `Button::is_active_low`

```rust
pub fn is_active_low(&self) -> bool
```

Whether the pin is low while the button is pressed.
