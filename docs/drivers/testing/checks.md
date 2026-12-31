# Checks for drivers

These need the feature `simulated` of `auris-device`. A driver calls them in its tests. Each of them panics if a rule of the kind is broken, and says which one. [Create a driver](/docs/drivers/create.md#6-test-it-without-the-part) shows one in use.

## `check::light`

```rust
pub fn light<L: Light>(
    mut new: impl FnMut() -> L,
    mut broken: impl FnMut(&mut L, bool),
    output: impl Fn(&L) -> u32,
)
```

For `light.v1`. `output` is any number that is larger if more light comes out, and 0 if it is dark.

**Parameters**

| Name | Type | What it is |
|---|---|---|
| `new` | `impl FnMut() -> L` | Makes a driver with a pretended part. |
| `broken` | `impl FnMut(&mut L, bool)` | Makes the part fail with `true`, and work again with `false`. |
| `output` | `impl Fn(&L) -> u32` | Says how much light comes out. |

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/device/src/check.rs#L143)

## `check::dim`

```rust
pub fn dim<L: Light + Dim>(
    mut new: impl FnMut() -> L,
    mut broken: impl FnMut(&mut L, bool),
    output: impl Fn(&L) -> u32,
)
```

For `light.dim.v1`, together with `light.v1`. `output` is that of `light`.

**Parameters**

| Name | Type | What it is |
|---|---|---|
| `new` | `impl FnMut() -> L` | Makes a driver with a pretended part. |
| `broken` | `impl FnMut(&mut L, bool)` | Makes the part fail with `true`, and work again with `false`. |
| `output` | `impl Fn(&L) -> u32` | Says how much light comes out. |

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/device/src/check.rs#L173)

## `check::color`

```rust
pub fn color<L: Light + Color>(
    mut new: impl FnMut() -> L,
    mut broken: impl FnMut(&mut L, bool),
    output: impl Fn(&L) -> [u32; 3],
)
```

For `light.color.v1`, together with `light.v1`. `output` is what comes out of red, green and blue.

**Parameters**

| Name | Type | What it is |
|---|---|---|
| `new` | `impl FnMut() -> L` | Makes a driver with a pretended part. |
| `broken` | `impl FnMut(&mut L, bool)` | Makes the part fail with `true`, and work again with `false`. |
| `output` | `impl Fn(&L) -> [u32; 3]` | Says how much red, green and blue comes out. |

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/device/src/check.rs#L245)

## `check::lights`

```rust
pub fn lights<L: Lights>(
    mut new: impl FnMut() -> L,
    mut broken: impl FnMut(&mut L, bool),
    output: impl Fn(&L, usize) -> u32,
)
```

For `light.strip.v1` and `light.bank.v1`. `output` is that of `light`, for the light with this number.

**Parameters**

| Name | Type | What it is |
|---|---|---|
| `new` | `impl FnMut() -> L` | Makes a driver with a pretended part. |
| `broken` | `impl FnMut(&mut L, bool)` | Makes the part fail with `true`, and work again with `false`. |
| `output` | `impl Fn(&L, usize) -> u32` | Says how much comes out of the light with this number. |

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/device/src/check.rs#L292)

## `check::light_sensor`

```rust
pub fn light_sensor<S: LightSensor>(
    mut new: impl FnMut() -> S,
    mut broken: impl FnMut(&mut S, bool),
    mut light: impl FnMut(&mut S, Illuminance),
)
```

For `sensor.light.v1`. `light` says how much light falls on the pretended part from now on.

**Parameters**

| Name | Type | What it is |
|---|---|---|
| `new` | `impl FnMut() -> S` | Makes a driver with a pretended part. |
| `broken` | `impl FnMut(&mut S, bool)` | Makes the part fail with `true`, and work again with `false`. |
| `light` | `impl FnMut(&mut S, Illuminance)` | Sets how much light falls on the part. |

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/device/src/check.rs#L41)

## `check::continuous_light`

```rust
pub fn continuous_light<S: LightSensor + ContinuousLight>(
    mut new: impl FnMut() -> S,
    mut broken: impl FnMut(&mut S, bool),
    mut light: impl FnMut(&mut S, Illuminance),
)
```

For `sensor.light.continuous.v1`, together with `sensor.light.v1`. `light` is that of
`light_sensor`.

**Parameters**

| Name | Type | What it is |
|---|---|---|
| `new` | `impl FnMut() -> S` | Makes a driver with a pretended part. |
| `broken` | `impl FnMut(&mut S, bool)` | Makes the part fail with `true`, and work again with `false`. |
| `light` | `impl FnMut(&mut S, Illuminance)` | Sets how much light falls on the part. |

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/device/src/check.rs#L86)
