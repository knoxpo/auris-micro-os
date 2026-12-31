# Distance

The sensor VL53L0X on an I2C bus. [A distance](/docs/sdk/devices.md#a-distance) shows it in use. **No real part was tried yet.**

To install, connect and configure it, see the page of [the VL53L0X](/docs/drivers/catalog/vl53l0x.md).

## `DistanceSensor`

```rust
pub struct DistanceSensor { /* private */ }
```

Measures how far away something is. Other devices can be on the same bus.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/wiring.rs#L173)

### `DistanceSensor::measure`

```rust
pub fn measure(&mut self, cx: &ThreadCx) -> Result<Reading<Distance>, DistanceError>
```

Measures once. The thread sleeps for about 40 ms, or half a second if the sensor stops
halfway, and as long as other threads use the bus. Without a sensor it fails at once, and
one that comes back works at the next call.

**Parameters**

| Name | Type | What it is |
|---|---|---|
| `cx` | `&ThreadCx` | The context of this thread, which sleeps meanwhile. |

**Returns** `Result<Reading<Distance>, DistanceError>`

The distance and when it was measured, or why there is none.

```rust
fn look(cx: &ThreadCx, sensor: &mut DistanceSensor) {
    match sensor.measure(cx) {
        Ok(reading) => println!("{} mm", reading.value.millimeters),
        Err(error) => println!("no distance: {error:?}"),
    }
}
```

## `Distance`

```rust
pub struct Distance {
    pub millimeters: u16,
    pub signal: u16,
    pub ambient: u16,
}
```

What the sensor measured.

**Fields**

| Name | Type | What it is |
|---|---|---|
| `millimeters` | `u16` | From the sensor to what is in front of it. |
| `signal` | `u16` | How much of its own light the sensor got back. A small number is an uncertain distance. The unit is a million light particles in a second, divided by 128. |
| `ambient` | `u16` | Light from elsewhere, in the same unit. |

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/drivers/vl53l0x/src/lib.rs#L55)

## `DistanceError`

```rust
pub type DistanceError = auris_vl53l0x::Error<I2cError>;
```

Why there is no distance.

[A distance](/docs/sdk/devices.md#a-distance) lists all of them. If the sensor measured and got no distance, the error has a `NoDistance` with the reason.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/wiring.rs#L169)

## `NoDistance`

```rust
pub enum NoDistance {
    WeakSignal,
    Unclear,
    TooClose,
    TooFar,
    Fault,
    Other(u8),
}
```

Why the sensor measured and got no distance.

**Variants**

| Name | What it is |
|---|---|
| `WeakSignal` | Too little light came back: nothing there, too far, or too dark. |
| `Unclear` | The answer does not fit one distance. |
| `TooClose` | Something is nearer than the sensor can measure. |
| `TooFar` | It is farther away than the sensor can measure. |
| `Fault` | The sensor found a fault in its own light source. |
| `Other` | A number that only ST knows. |

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/drivers/vl53l0x/src/lib.rs#L79)
