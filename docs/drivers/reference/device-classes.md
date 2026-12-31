# Kinds of devices in detail

All of this is in `auris::device`, and in the package `auris-device` for a driver. [Kinds of devices](/docs/drivers/device-classes.md) shows it in use, and says that it **was only simulated**. Version 1 of each kind can still change until real parts were tried.

| Page | Has |
|---|---|
| [Lights](/docs/drivers/reference/device-classes/light.md) | `light.v1`, `light.dim.v1`, `light.color.v1`, `light.strip.v1` and `light.bank.v1` |
| [Light sensors](/docs/drivers/reference/device-classes/light-sensor.md) | `sensor.light.v1` and `sensor.light.continuous.v1` |
| [For drivers](/docs/drivers/reference/device-classes/for-drivers.md) | The clock, and what the board module gives to a driver |

Pretended devices and the checks for drivers are in [Testing](/docs/drivers/testing.md).

The rest of this page is the same for every kind.

## `device::wait`

```rust
pub fn wait<F: Future>(call: F) -> F::Output
```

Calls a device from a thread, such as `wait(lamp.turn(true))`. The bus and the clock of such a device
put the thread to sleep, so nothing is left to wait for afterwards. An async task uses `.await` instead.

**Panics.** If something is left to wait for. A driver may wait only for the bus and the clock that it was given.

**Parameters**

| Name | Type | What it is |
|---|---|---|
| `call` | `F` | The call of a device, without `.await`. |

**Returns** `F::Output`

What the call returns.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/device/src/lib.rs#L148)

```rust
match wait(lamp.turn(true)) {
    Ok(()) => println!("on"),
    Err(error) => println!("{error:?}"),
}
```

## `device::Error`

```rust
pub enum Error {
    NoAnswer,
    Bus,
    Timeout,
    WrongDevice,
    Damaged,
    NotStarted,
    NoPower,
    Restarted,
    NoValue(Reason),
    Unsupported,
    Fault,
}
```

Why a device did not do what it was told. It is the same for all drivers, so a program does not depend
on the part. Who needs the exact error of a bus uses the driver directly.

**Variants**

| Name | What it is |
|---|---|
| `NoAnswer` | Nobody answers at its address: the part is missing or has no power. |
| `Bus` | The bus or the pin failed, or the part refused a byte. |
| `Timeout` | The part answers, but did not finish in time. |
| `WrongDevice` | Another part answers in its place. |
| `Damaged` | The answer arrived with a mistake in it. |
| `NotStarted` | The program did not start the continuous measurement, or it has ended it. |
| `NoPower` | The part says that its power is not enough. |
| `Restarted` | The part lost its power for a moment, and with it the value. |
| `NoValue` | The part measured and got no value. |
| `Unsupported` | The device cannot do this, such as change a light that it does not have. |
| `Fault` | The part says that it is broken. |

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/device/src/lib.rs#L76)

### `device::Error::i2c`

```rust
pub fn i2c(error: impl i2c::Error) -> Self
```

For a driver on an I2C bus.

**Parameters**

| Name | Type | What it is |
|---|---|---|
| `error` | `impl i2c::Error` | Any error of an I2C bus with the traits of `embedded-hal`. |

**Returns** `Self`

`NoAnswer` if nobody has the address, otherwise mostly `Bus`.

### `device::Error::spi`

```rust
pub fn spi(_: impl spi::Error) -> Self
```

For a driver on SPI, where nobody notices that a part is missing.

### `device::Error::pin`

```rust
pub fn pin(_: impl digital::Error) -> Self
```

For a driver on a pin.

### `device::Error::pwm`

```rust
pub fn pwm(_: impl pwm::Error) -> Self
```

For a driver on a PWM output.

## `device::Reason`

```rust
pub enum Reason {
    WeakSignal,
    Unclear,
    TooClose,
    TooFar,
}
```

Why a part measured and got no value.

**Variants**

| Name | What it is |
|---|---|
| `WeakSignal` | Too little came back, such as light or sound: nothing there, or too far. |
| `Unclear` | The answer does not fit one value, or only the maker knows what it means. |
| `TooClose` | Something is nearer than the part can measure. |
| `TooFar` | It is farther away than the part can measure. |

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/device/src/lib.rs#L104)

## `device::Reading`

```rust
pub struct Reading<T> {
    pub value: T,
    pub at: Time,
    pub quality: Quality,
}
```

What a sensor measured.

**Fields**

| Name | Type | What it is |
|---|---|---|
| `value` | `T` | Its type has the unit, such as `Illuminance { millilux }`. |
| `at` | `Time` | When the driver got it. How old it may be is for the program to say. |
| `quality` | `Quality` | Whether it is the value itself or only a limit. |

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/device/src/lib.rs#L44)

### `device::Reading::new`

```rust
pub const fn new(value: T, at: Time, quality: Quality) -> Self
```

For a driver.

**Parameters**

| Name | Type | What it is |
|---|---|---|
| `value` | `T` | What was measured, with its unit in the type. |
| `at` | `Time` | The time from the clock of the driver. |
| `quality` | `Quality` | `Good`, or what is wrong with it. |

## `device::Quality`

```rust
pub enum Quality {
    Good,
    AtLeast,
    AtMost,
    Uncertain,
}
```

How far a value can be trusted.

**Variants**

| Name | What it is |
|---|---|
| `Good` | The value is what the part measured. |
| `AtLeast` | The end of the range. The real value is there or above. |
| `AtMost` | Too little to tell from nothing. The real value is there or below. |
| `Uncertain` | Disturbed, not calibrated, or perhaps an old value. |

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/device/src/lib.rs#L62)

## `device::Time`

```rust
pub struct Time(pub u64);
```

Microseconds since the start of the chip.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/device/src/lib.rs#L34)
