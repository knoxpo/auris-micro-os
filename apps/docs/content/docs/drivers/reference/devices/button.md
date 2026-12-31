---
description: A button on a pin, with its presses, long presses and releases.
branch: main
code:
  - tools/board/src/drivers.rs
  - crates/auris/src/wiring.rs
  - drivers/gpio-button/src/lib.rs
---

# Button

A button between a pin and ground, or between a pin and 3.3 V. [Buttons](../../../sdk/devices.md#buttons) shows it in use.

To install, connect and configure it, see the page of [the button](../../catalog/gpio-button.md).

::api crates/auris/src/wiring.rs Button
- poll.cx: The context of this thread. It has the time.
- poll.returns: What has happened since the last call, or `None`.
- next.cx: The context of this thread, which sleeps.
- next.deadline: When to give up. `Deadline::NEVER` waits for ever.
- next.returns: What happened, or `TimedOut` if nothing did until then.
- is_pressed.returns: `true` while it is held.

::demo button-events Hold a button for longer or shorter, to see which events a thread gets. The settings are those of a board file that names none: 50 ms to be steady, and 1000 ms for a long press.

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

::api drivers/gpio-button/src/lib.rs Event as ButtonEvent
- Event: What a button reports. `Pressed` comes first, and `Released` last.
- Event.Pressed: It went down, and stayed there for `debounce_ms`.
- Event.Released: It was let go.
