# Light sensors

[A light sensor](/docs/drivers/device-classes.md#a-light-sensor) shows these in use.

## `light_sensor::v1::LightSensor`

```rust
pub trait LightSensor {
    fn light_limits(&self) -> LightLimits;

    async fn measure_light(&mut self) -> Result<Reading<Illuminance>, Error>;
}
```

`sensor.light.v1`: measures light.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/device/src/light_sensor/v1.rs#L41)

### `light_sensor::v1::LightSensor::light_limits`

```rust
fn light_limits(&self) -> LightLimits;
```

They stay the same for as long as the program runs.

**Returns** `LightLimits;`

The range, and how long a value takes.

### `light_sensor::v1::LightSensor::measure_light`

```rust
async fn measure_light(&mut self) -> Result<Reading<Illuminance>, Error>;
```

Measures once, and gives a value from after this call. It ends a continuous measurement, also if
it fails. After an error, the next call starts from the beginning.

Too bright is `AtLeast` with the end of the range. Too dark to tell from full darkness is `AtMost`,
and never 0 lx.

**Returns** `Result<Reading<Illuminance>, Error>;`

The light with its time and quality, or why there is no value.

## `light_sensor::v1::ContinuousLight`

```rust
pub trait ContinuousLight {
    async fn start_light(&mut self) -> Result<(), Error>;

    async fn next_light(&mut self) -> Result<Reading<Illuminance>, Error>;

    async fn stop_light(&mut self) -> Result<(), Error>;
}
```

`sensor.light.continuous.v1`: measures light again and again.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/device/src/light_sensor/v1.rs#L59)

### `light_sensor::v1::ContinuousLight::start_light`

```rust
async fn start_light(&mut self) -> Result<(), Error>;
```

Starts measuring, or starts anew. After an error, `next_light` tries it again.

**Returns** `Result<(), Error>;`

`Ok` once the sensor measures.

### `light_sensor::v1::ContinuousLight::next_light`

```rust
async fn next_light(&mut self) -> Result<Reading<Illuminance>, Error>;
```

Waits until there is a value that nobody had yet. After an error, the next call starts the part
again. `NotStarted` comes only before `start_light`, and after `stop_light` or `measure_light`.

**Returns** `Result<Reading<Illuminance>, Error>;`

As for `measure_light`.

### `light_sensor::v1::ContinuousLight::stop_light`

```rust
async fn stop_light(&mut self) -> Result<(), Error>;
```

Ends it. After an error the part may go on, but `next_light` still says `NotStarted`.

Ends the continuous measurement.

**Returns** `Result<(), Error>;`

`Ok` once the sensor has stopped.

## `light_sensor::v1::Illuminance`

```rust
pub struct Illuminance {
    pub millilux: u32,
}
```

How much light falls on the sensor.

**Fields**

| Name | Type | What it is |
|---|---|---|
| `millilux` | `u32` | Thousandths of a lux. A lit room has some 300 lx. |

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/device/src/light_sensor/v1.rs#L6)

## `light_sensor::v1::LightLimits`

```rust
pub struct LightLimits {
    pub finest: Illuminance,
    pub most: Illuminance,
    pub usual_ms: u32,
}
```

What a light sensor can measure, with the settings that it has.

**Fields**

| Name | Type | What it is |
|---|---|---|
| `finest` | `Illuminance` | The smallest step there is, not that of every value. |
| `most` | `Illuminance` | The end of the range. |
| `usual_ms` | `u32` | About how long `measure_light` takes. A driver gives the longest time that it waits, so most values come no later. It is no promise, because the bus and other threads take time too. |

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/device/src/light_sensor/v1.rs#L14)

### `light_sensor::v1::LightLimits::new`

```rust
pub const fn new(finest: Illuminance, most: Illuminance, usual_ms: u32) -> Self
```

For a driver.

**Parameters**

| Name | Type | What it is |
|---|---|---|
| `finest` | `Illuminance` | The smallest step. |
| `most` | `Illuminance` | The end of the range. |
| `usual_ms` | `u32` | How long one value takes, in milliseconds. |
