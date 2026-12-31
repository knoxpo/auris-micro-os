# Pretended devices

These need the feature `simulated` of `auris-device`. A test on your computer gives them to the function that takes any light or any light sensor.

```toml
[dev-dependencies]
auris-device = { path = "../auris-micro-os/crates/device", features = ["simulated"] }
```

## `simulated::SimulatedLight`

```rust
pub struct SimulatedLight { /* private */ }
```

Keeps what it was told. It is dark at first.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/device/src/simulated.rs#L110)

### `simulated::SimulatedLight::new`

```rust
pub const fn new() -> Self
```

Dark, and it works.

### `simulated::SimulatedLight::fail`

```rust
pub fn fail(&mut self, error: Option<Error>)
```

Fails with this error, until it gets `None`. Meanwhile the light stays as it is. What comes before
the first `turn` does not reach a light, so that never fails.

**Parameters**

| Name | Type | What it is |
|---|---|---|
| `error` | `Option<Error>` | What each call returns from now on, or `None` to work again. |

### `simulated::SimulatedLight::shows`

```rust
pub const fn shows(&self) -> Rgb
```

What comes out of it: its colour with its brightness, and black if it is off.

**Returns** `Rgb`

The colour that somebody would see.

## `simulated::SimulatedLights`

```rust
pub struct SimulatedLights<V, const N: usize> { /* private */ }
```

A strip of `N` lights with the value `Rgb`, or a bank with `Brightness`. All are off at first.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/device/src/simulated.rs#L190)

### `simulated::SimulatedLights::new`

```rust
pub const fn new() -> Self
```

All off, and it works.

### `simulated::SimulatedLights::fail`

```rust
pub fn fail(&mut self, error: Option<Error>)
```

Fails each call with this error, until it gets `None`. Meanwhile the lights stay as they are.

**Parameters**

| Name | Type | What it is |
|---|---|---|
| `error` | `Option<Error>` | What each call returns from now on, or `None` to work again. |

### `simulated::SimulatedLights::shows`

```rust
pub const fn shows(&self) -> &[V; N]
```

What comes out of each.

**Returns** `&[V; N]`

One value for each light.

## `simulated::SimulatedLightSensor`

```rust
pub struct SimulatedLightSensor<'a> { /* private */ }
```

Gives one prepared answer after the other, also errors. Each measurement takes 100 ms of its own time.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/device/src/simulated.rs#L19)

### `simulated::SimulatedLightSensor::LIMITS`

```rust
pub const LIMITS: LightLimits = LightLimits::new(FINEST, MOST, 100);
```

From 0.01 to 100,000 lx.

### `simulated::SimulatedLightSensor::new`

```rust
pub const fn new(answers: &'a [LightAnswer]) -> Self
```

After these answers, the last one comes for good. With none, nobody answers.

**Parameters**

| Name | Type | What it is |
|---|---|---|
| `answers` | `&'a [LightAnswer]` | What it says, one after the other. |

### `simulated::SimulatedLightSensor::sees`

```rust
pub fn sees(&mut self, light: Illuminance)
```

Drops the answers that are left. From now on it measures this much light, as a real part would:
with `AtMost` in the dark and `AtLeast` above its range.

**Parameters**

| Name | Type | What it is |
|---|---|---|
| `light` | `Illuminance` | How much light there is from now on. |

### `simulated::SimulatedLightSensor::fail`

```rust
pub fn fail(&mut self, error: Option<Error>)
```

Fails each call with this error, until it gets `None`. No answer is lost meanwhile.

**Parameters**

| Name | Type | What it is |
|---|---|---|
| `error` | `Option<Error>` | What each call returns from now on, or `None` to work again. |

## `simulated::LightAnswer`

```rust
pub type LightAnswer = Result<(Illuminance, Quality), Error>;
```

What a pretended light sensor says to one measurement.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/device/src/simulated.rs#L10)
