---
description: A light on a pin, on or off.
branch: main
code:
  - tools/board/src/drivers.rs
  - crates/auris/src/wiring.rs
---

# Light

It switches one pin. [Lights](../../../sdk/devices.md#lights) shows them in use. For a brightness, see [the kinds of lights](../device-classes/light.md).

To install, connect and configure it, see the page of [the light](../../catalog/gpio-led.md).

::api crates/auris/src/wiring.rs Light
- Light= A light, on or off. It is off at first, and after a panic. While the chip resets, only a resistor on the board can keep it off.
- set: Switches it at once.
- set.on: `true` for on, `false` for off.
- is_on: What was set last. Nothing measures the light itself.
- in_thread.cx: The context of this thread.
- in_thread.returns: The same light, for a function that takes any `light::v1::Light`.

```rust
fn blink(cx: &ThreadCx, light: &mut Light) {
    light.set(!light.is_on());
    cx.sleep(Duration::from_millis(500));
}
```
