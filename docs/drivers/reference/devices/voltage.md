# Voltage

A pin of the ADC, such as for a battery. [A voltage](/docs/sdk/devices.md#a-voltage) shows it in use, and [Board files](/docs/boards/board-files.md#a-voltage) says how to calibrate it. **The pin must never get more than 3.3 V.**

To install, connect and configure it, see the page of [the voltage](/docs/drivers/catalog/adc-voltage.md).

## `VoltageInput`

```rust
pub struct VoltageInput { /* private */ }
```

A voltage, such as that of a battery, on the pin itself or behind two resistors.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/wiring.rs#L198)

### `VoltageInput::measure`

```rust
pub fn measure(&mut self, cx: &ThreadCx) -> Result<Reading<Voltage>, AnalogError>
```

Reads the pin 16 times and takes the average. If one of them fails, there is no voltage: for
example, the pin has to be between 0.15 and about 2.2 V.

**Parameters**

| Name | Type | What it is |
|---|---|---|
| `cx` | `&ThreadCx` | The context of this thread. |

**Returns** `Result<Reading<Voltage>, AnalogError>`

The voltage and when it was measured, or why there is none.

```rust
fn check(cx: &ThreadCx, battery: &mut VoltageInput) {
    match battery.measure(cx) {
        Ok(reading) => println!("{} mV", reading.value.millivolts),
        Err(error) => println!("no voltage: {error:?}"),
    }
}
```

## `Voltage`

```rust
pub struct Voltage {
    pub millivolts: u32,
    pub calibrated: bool,
}
```

A voltage, and not how full a battery is.

**Fields**

| Name | Type | What it is |
|---|---|---|
| `millivolts` | `u32` | Before the resistors, if there are some. |
| `calibrated` | `bool` | Corrected with measurements on this board. If not, resistors and ADC can both be several percent off. |

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/drivers/adc-voltage/src/lib.rs#L16)

## `AnalogError`

```rust
pub enum AnalogError {
    InUse,
    NoResult,
    TooLow,
    TooHigh,
}
```

Why there is no voltage.

**Variants**

| Name | What it is |
|---|---|
| `InUse` | The noise source of the random numbers has the ADC. |
| `NoResult` | The ADC did not answer. |
| `TooLow` | Close to 0 V, below what the ADC can tell. |
| `TooHigh` | Above about 2.2 V, where readings are no longer proportional to the voltage. |

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/ports/esp32/kernel/src/adc.rs#L15)
