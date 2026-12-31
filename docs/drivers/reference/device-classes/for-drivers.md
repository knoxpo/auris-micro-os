# For drivers

[Create a driver](/docs/drivers/create.md) shows these in use.

## `device::Clock`

```rust
pub trait Clock {
    fn now(&self) -> Time;
}
```

Says what time it is. Every driver gets something with this trait and `DelayNs`.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/device/src/lib.rs#L37)

### `device::Clock::now`

```rust
fn now(&self) -> Time;
```

The time since the start of the chip.

## `device::InThread`

```rust
pub struct InThread<T>(pub T);
```

Makes a bus or a clock that puts the thread to sleep fit a driver, which is async.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/device/src/lib.rs#L159)

## `light::v1::Wanted`

```rust
pub struct Wanted {
    pub brightness: Brightness,
    pub color: Rgb,
}
```

For a driver of one light: what the program wants, and what the light accepted.

```rust
async fn set_brightness(&mut self, to: Brightness) -> Result<(), Error> {
    self.wanted.brightness = to;
    self.show() // begins with `send`, and ends with `accepted` if the light took it
}
```

**Fields**

| Name | Type | What it is |
|---|---|---|
| `brightness` | `Brightness` | What `set_brightness` got last. |
| `color` | `Rgb` | What `set_color` got last. |

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/device/src/light/v1.rs#L209)

### `light::v1::Wanted::NEW`

```rust
pub const NEW: Self = Self
```

Full and white, and nobody has said yet whether it is on.

### `light::v1::Wanted::turn`

```rust
pub const fn turn(&mut self, on: bool)
```

For `Light::turn`. Nothing is sent yet.

**Parameters**

| Name | Type | What it is |
|---|---|---|
| `on` | `bool` | What `Light::turn` got. |

### `light::v1::Wanted::send`

```rust
pub const fn send(&mut self) -> Option<bool>
```

Whether the light has to be on now. `None` before the first `turn`: then send nothing. Until
`accepted`, nobody knows what the light shows, also if a task drops the call
halfway.

### `light::v1::Wanted::accepted`

```rust
pub const fn accepted(&mut self)
```

The light took all of it.

### `light::v1::Wanted::is_on`

```rust
pub const fn is_on(&self) -> Option<bool>
```

For `Light::is_on`.

## `light::v1::LightValue`

```rust
pub trait LightValue: Copy {
    const OFF: Self;

    fn new(color: Rgb, brightness: Brightness) -> Self;
}
```

What one light of a strip or a bank can show: `Rgb` or `Brightness`.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/device/src/light/v1.rs#L104)

### `light::v1::LightValue::new`

```rust
fn new(color: Rgb, brightness: Brightness) -> Self;
```

The nearest to this colour with this brightness. A light without colours leaves the colour out.

**Parameters**

| Name | Type | What it is |
|---|---|---|
| `color` | `Rgb` | The colour that is wanted. |
| `brightness` | `Brightness` | How bright it has to be. |

## What the board module gives to a driver from a package

These are in `auris::wiring`. `ThreadClock` is also a delay for [any crate that wants one](/docs/drivers/use-a-driver.md#a-crate-that-does-not-know-auris).

## `ThreadClock`

```rust
pub struct ThreadClock<'a>(/* private */);
```

The clock of a driver in a thread. The thread sleeps while the driver waits.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/wiring/outside.rs#L12)

### `ThreadClock::new`

```rust
pub const fn new(cx: &'a ThreadCx) -> Self
```

For the thread that has this `cx`.

**Parameters**

| Name | Type | What it is |
|---|---|---|
| `cx` | `&'a ThreadCx` | The context of this thread, which sleeps while the driver waits. |

## `TaskClock`

```rust
pub struct TaskClock(/* private */);
```

The clock of a driver in an async task. Other tasks go on while the driver waits.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/wiring/outside.rs#L76)

## `TaskBus`

```rust
pub struct TaskBus(/* private */);
```

The bus of a driver in an async task. It is not async yet: all tasks of the thread wait during a
transfer.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/wiring/outside.rs#L47)
