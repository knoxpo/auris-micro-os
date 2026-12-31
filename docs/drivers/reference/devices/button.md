# Button

A button between a pin and ground, or between a pin and 3.3 V. [Buttons](/docs/sdk/devices.md#buttons) shows it in use.

To install, connect and configure it, see the page of [the button](/docs/drivers/catalog/gpio-button.md).

## `Button`

```rust
pub struct Button {
    pub wake: bool,
    pub edge_interrupt: bool,
}
```

Reports when it is pressed, held for long, and let go. A button that is held at the start does
nothing until it was let go once.

**Fields**

| Name | Type | What it is |
|---|---|---|
| `wake` | `bool` | Wakes the chip from deep sleep, if `auris.toml` has `[services.sleep]`. |
| `edge_interrupt` | `bool` | May use the one edge interrupt of its group of pins. Nothing does that yet. |

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/wiring.rs#L55)

### `Button::POLL`

```rust
pub const POLL: Duration = Duration::from_millis(5);
```

Short enough for the bouncing of a contact.

### `Button::poll`

```rust
pub fn poll(&mut self, cx: &ThreadCx) -> Option<ButtonEvent>
```

Looks at the button without waiting. For a thread that watches several, or does other work:
call it every `POLL`. It cannot see a press that comes and goes between two
calls.

**Parameters**

| Name | Type | What it is |
|---|---|---|
| `cx` | `&ThreadCx` | The context of this thread. It has the time. |

**Returns** `Option<ButtonEvent>`

What has happened since the last call, or `None`.

### `Button::next`

```rust
pub fn next(&mut self, cx: &ThreadCx, deadline: Deadline) -> Result<ButtonEvent, TimedOut>
```

Sleeps until something happens, and looks at the button every `POLL`. With light sleep,
it does not look while the button is at rest: the pin wakes the device.

**Parameters**

| Name | Type | What it is |
|---|---|---|
| `cx` | `&ThreadCx` | The context of this thread, which sleeps. |
| `deadline` | `Deadline` | When to give up. `Deadline::NEVER` waits for ever. |

**Returns** `Result<ButtonEvent, TimedOut>`

What happened, or `TimedOut` if nothing did until then.

### `Button::is_pressed`

```rust
pub fn is_pressed(&self) -> bool
```

As of the last look, without the bouncing.

**Returns** `bool`

`true` while it is held.

Interactive on the website: Hold a button for longer or shorter, to see which events a thread gets. The settings are those of a board file that names none: 50 ms to be steady, and 1000 ms for a long press.

```rust
fn watch(cx: &ThreadCx, bell: &mut Button) {
    match bell.next(cx, Deadline::NEVER) {
        Ok(ButtonEvent::Pressed) => println!("pressed"),
        Ok(ButtonEvent::LongPressed) => println!("still pressed"),
        Ok(ButtonEvent::Released) => println!("let go"),
        Err(TimedOut) => println!("nothing happened"),
    }
}
```

## `ButtonEvent`

```rust
pub enum ButtonEvent {
    Pressed,
    LongPressed,
    Released,
}
```

What a button reports. `Pressed` comes first, and `Released` last.

**Variants**

| Name | What it is |
|---|---|
| `Pressed` | It went down, and stayed there for `debounce_ms`. |
| `LongPressed` | Still held, after the time for a long press. Comes once, between the other two. |
| `Released` | It was let go. |

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/drivers/gpio-button/src/lib.rs#L12)
