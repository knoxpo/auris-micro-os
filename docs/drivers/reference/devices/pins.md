# Pins

The other devices are made of these. They are public so that the board module can name them. A program has [no way to a pin by its number](/docs/sdk/board-module.md#no-pins-by-number).

## `Input`

```rust
pub struct Input(/* private */);
```

A pin as an input.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/ports/esp32/chip/src/pin.rs#L597)

### `Input::new`

```rust
pub fn new(pin: Pin, pull: Pull) -> Self
```

**Panics.** As `Pin::input` does.

`pull` says what the pin reads while nothing drives it.

**Parameters**

| Name | Type | What it is |
|---|---|---|
| `pin` | `Pin` | The pin of the chip. |
| `pull` | `Pull` | Its weak resistor. |

### `Input::number`

```rust
pub fn number(&self) -> u8
```

Which pin it is, to wake the chip by it.

**Returns** `u8`

Such as 32 for GPIO32.

## `Output`

```rust
pub struct Output(/* private */);
```

A pin as an output.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/ports/esp32/chip/src/pin.rs#L631)

### `Output::new`

```rust
pub fn new(pin: Pin, high: bool) -> Self
```

`high` is the level that switches off what is connected. A panic goes back to it.

**Panics.** As `Pin::output` does.

**Parameters**

| Name | Type | What it is |
|---|---|---|
| `pin` | `Pin` | The pin of the chip. |
| `high` | `bool` | The level that means off. |

## `Pull`

```rust
pub enum Pull {
    None,
    Up,
    Down,
}
```

A weak resistor inside the chip, up or down, or none.

**Variants**

| Name | What it is |
|---|---|
| `None` | The pin reads anything while nothing drives it. |
| `Up` | It reads high then. |
| `Down` | It reads low then. |

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/ports/esp32/chip/src/pin.rs#L9)

## `AnalogPin`

```rust
pub struct AnalogPin(/* private */);
```

A pin that measures voltages. There is no digital input or output on it.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/ports/esp32/kernel/src/adc.rs#L28)

### `AnalogPin::new`

```rust
pub const fn new(pin: Pin) -> Self
```

Changes nothing on the pin yet. In a constant, a wrong pin does not compile.

**Panics.** If the pin is not on ADC1.

**Parameters**

| Name | Type | What it is |
|---|---|---|
| `pin` | `Pin` | A pin of ADC1. |

### `AnalogPin::millivolts`

```rust
pub fn millivolts(&mut self, cx: &ThreadCx) -> Result<u16, AnalogError>
```

Measures the voltage on the pin once, from 0.15 to about 2.2 V. Takes some 10 microseconds,
after those of other threads. The pin has no pull.

How exact this is has not been measured yet. If the factory has not stored how this chip
measures, it can be 10 % off.

**Parameters**

| Name | Type | What it is |
|---|---|---|
| `cx` | `&ThreadCx` | The context of this thread. |

**Returns** `Result<u16, AnalogError>`

The voltage in thousandths of a volt, or why there is none.
