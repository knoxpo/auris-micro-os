# Light

It switches one pin. [Lights](/docs/sdk/devices.md#lights) shows them in use. For a brightness, see [the kinds of lights](/docs/drivers/reference/device-classes/light.md).

To install, connect and configure it, see the page of [the light](/docs/drivers/catalog/gpio-led.md).

## `Light`

```rust
pub struct Light(/* private */);
```

A light, on or off. It is off at first, and after a panic. While the chip resets, only a resistor on the board can keep it off.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/wiring.rs#L136)

### `Light::set`

```rust
pub fn set(&mut self, on: bool)
```

Switches it at once.

**Parameters**

| Name | Type | What it is |
|---|---|---|
| `on` | `bool` | `true` for on, `false` for off. |

### `Light::is_on`

```rust
pub fn is_on(&self) -> bool
```

What was set last. Nothing measures the light itself.

### `Light::in_thread`

```rust
pub fn in_thread(&mut self, _cx: &ThreadCx) -> impl light::v1::Light
```

For a program that takes any light, with the trait `Light` of `auris::device`.

**Parameters**

| Name | Type | What it is |
|---|---|---|
| `cx` | `&ThreadCx` | The context of this thread. |

**Returns** `impl light::v1::Light`

The same light, for a function that takes any `light::v1::Light`.

```rust
fn blink(cx: &ThreadCx, light: &mut Light) {
    light.set(!light.is_on());
    cx.sleep(Duration::from_millis(500));
}
```
