# Lights

[A program for any light](/docs/drivers/device-classes.md) shows these in use. Each trait is one kind that a board file can ask for:

| In the board file | Trait | For |
|---|---|---|
| `light.v1` | `Light` | On and off |
| `light.dim.v1` | `Dim` | A brightness |
| `light.color.v1` | `Color` | A colour |
| `light.strip.v1` | `Lights` with `Rgb` | Many lights with colours |
| `light.bank.v1` | `Lights` with `Brightness` | Many lights without |

## `light::v1::Light`

```rust
pub trait Light {
    async fn turn(&mut self, on: bool) -> Result<(), Error>;

    fn is_on(&self) -> Option<bool>;
}
```

`light.v1`: a light, on or off.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/device/src/light/v1.rs#L66)

### `light::v1::Light::turn`

```rust
async fn turn(&mut self, on: bool) -> Result<(), Error>;
```

Turns it on or off. After an error nobody knows what the light shows, and the next call that
works, of any kind, brings what was wanted last.

**Parameters**

| Name | Type | What it is |
|---|---|---|
| `on` | `bool` | `true` for on, `false` for off. |

**Returns** `Result<(), Error>;`

`Ok` once the light has accepted it.

### `light::v1::Light::is_on`

```rust
fn is_on(&self) -> Option<bool>;
```

What was last accepted. `None` before the first `turn` and after an error. Nothing measures the
light itself.

**Returns** `Option<bool>;`

`None` if nobody knows.

## `light::v1::Dim`

```rust
pub trait Dim {
    async fn set_brightness(&mut self, to: Brightness) -> Result<(), Error>;

    fn brightness_steps(&self) -> u16;
}
```

`light.dim.v1`: a light with a brightness.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/device/src/light/v1.rs#L82)

### `light::v1::Dim::set_brightness`

```rust
async fn set_brightness(&mut self, to: Brightness) -> Result<(), Error>;
```

It is full at the start. This does not turn the light on. Before the first `turn` of `Light` it
is only kept. Above 0 the light never becomes dark.

Sets how bright the light is when it is on.

**Parameters**

| Name | Type | What it is |
|---|---|---|
| `to` | `Brightness` | From `Brightness(0)` to `Brightness::FULL`. |

**Returns** `Result<(), Error>;`

`Ok` once it is accepted or kept.

### `light::v1::Dim::brightness_steps`

```rust
fn brightness_steps(&self) -> u16;
```

How many steps of brightness there are above off.

## `light::v1::Color`

```rust
pub trait Color {
    async fn set_color(&mut self, to: Rgb) -> Result<(), Error>;
}
```

`light.color.v1`: a light with a colour.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/device/src/light/v1.rs#L97)

### `light::v1::Color::set_color`

```rust
async fn set_color(&mut self, to: Rgb) -> Result<(), Error>;
```

It is white at the start. This does not turn the light on. Before the first `turn` of `Light` it
is only kept.

Sets the colour that the light has when it is on.

**Parameters**

| Name | Type | What it is |
|---|---|---|
| `to` | `Rgb` | The colour. The brightness stays. |

**Returns** `Result<(), Error>;`

`Ok` once it is accepted or kept.

## `light::v1::Lights`

```rust
pub trait Lights {
    type Value: LightValue;

    fn count(&self) -> usize;

    fn steps(&self) -> u16;

    async fn write(&mut self, first: usize, values: &[Self::Value]) -> Result<(), Error>;

    async fn fill(&mut self, value: Self::Value) -> Result<(), Error>;
}
```

`light.strip.v1` with the value `Rgb`, and `light.bank.v1` with `Brightness`: many lights in a row.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/device/src/light/v1.rs#L134)

### `light::v1::Lights::count`

```rust
fn count(&self) -> usize;
```

How many lights there are.

### `light::v1::Lights::steps`

```rust
fn steps(&self) -> u16;
```

How many steps of brightness each has above off.

### `light::v1::Lights::write`

```rust
async fn write(&mut self, first: usize, values: &[Self::Value]) -> Result<(), Error>;
```

Sets the lights from `first` on. The others stay as they were wanted last, which is off at the
start. All of them change at once.

Each call can send everything, so write many at once and not one after the other. After an error,
the next call that works brings what was wanted before too. Lights that are not there are
`Unsupported`, and then nothing changes.

**Parameters**

| Name | Type | What it is |
|---|---|---|
| `first` | `usize` | The number of the first light to change, from 0. |
| `values` | `&[Self::Value]` | One for each light from there on. |

**Returns** `Result<(), Error>;`

`Unsupported` if there are not so many lights.

### `light::v1::Lights::fill`

```rust
async fn fill(&mut self, value: Self::Value) -> Result<(), Error>;
```

Sets all lights to one value.

**Parameters**

| Name | Type | What it is |
|---|---|---|
| `value` | `Self::Value` | What each of them shows then. |

**Returns** `Result<(), Error>;`

`Ok` once all have accepted it.

## `light::v1::Brightness`

```rust
pub struct Brightness(pub u16);
```

How much light comes out, and not what the eye sees: half of it looks much brighter than half.
0 is dark, and `u16::MAX` is full.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/device/src/light/v1.rs#L10)

### `light::v1::Brightness::FULL`

```rust
pub const FULL: Self = Self(u16::MAX);
```

All the light there is.

### `light::v1::Brightness::percent`

```rust
pub const fn percent(percent: u8) -> Self
```

More than 100 is full.

**Parameters**

| Name | Type | What it is |
|---|---|---|
| `percent` | `u8` | From 0 to 100. |

### `light::v1::Brightness::step_of`

```rust
pub const fn step_of(self, steps: u16) -> u16
```

For a driver: the step of a part that has `steps` of them above off. Only a brightness of 0 is
step 0.

**Parameters**

| Name | Type | What it is |
|---|---|---|
| `steps` | `u16` | What `brightness_steps` of the driver says. |

### `light::v1::Brightness::of_color`

```rust
pub const fn of_color(self, color: u8) -> Self
```

For a driver: what is left of it for one colour of an LED, where 255 is all. It becomes 0 only if
one of the two is 0.

**Parameters**

| Name | Type | What it is |
|---|---|---|
| `color` | `u8` | Red, green or blue of an `Rgb`. |

## `light::v1::Rgb`

```rust
pub struct Rgb {
    pub red: u8,
    pub green: u8,
    pub blue: u8,
}
```

How much of each colour, where 255 is all of it. Like the brightness, it is the light that comes out.

**Fields**

| Name | Type | What it is |
|---|---|---|
| `red` | `u8` | From 0 to 255. |
| `green` | `u8` | From 0 to 255. |
| `blue` | `u8` | From 0 to 255. |

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/device/src/light/v1.rs#L45)

### `light::v1::Rgb::BLACK`

```rust
pub const BLACK: Self = Self::new(0, 0, 0);
```

No light.

### `light::v1::Rgb::WHITE`

```rust
pub const WHITE: Self = Self::new(255, 255, 255);
```

All of each colour.

### `light::v1::Rgb::new`

```rust
pub const fn new(red: u8, green: u8, blue: u8) -> Self
```

Red, green and blue.

**Parameters**

| Name | Type | What it is |
|---|---|---|
| `red` | `u8` | From 0 to 255. |
| `green` | `u8` | From 0 to 255. |
| `blue` | `u8` | From 0 to 255. |

## `light::v1::AsOne`

```rust
pub struct AsOne<L> { /* private */ }
```

A whole strip or bank as one light, for a program that knows only a single one.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/device/src/light/v1.rs#L251)

### `light::v1::AsOne::new`

```rust
pub const fn new(lights: L) -> Self
```

Makes one light of them.

**Parameters**

| Name | Type | What it is |
|---|---|---|
| `lights` | `L` | The strip or the bank. |
