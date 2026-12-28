# Driver packages

Each driver is a package of its own that knows no chip and no kernel. A program on Auris uses the [devices](/docs/drivers/reference/devices.md) instead, which connect these to both. [How a driver is made](/docs/drivers/inside.md) has their rules.

`P` is any pin, `B` any I2C bus and `E` its error, from the traits of `embedded-hal` 1.0.

**Package `auris-gpio-button`**

## `Button`

```rust
pub struct Button<P> { /* private */ }
```

A button on a pin. It does not wait: call `poll` every few milliseconds with the time.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/drivers/gpio-button/src/lib.rs#L31)

### `Button::new`

```rust
pub const fn new(input: P, active_low: bool, debounce_ms: u32, long_press_ms: u32) -> Self
```

`active_low` if pressed means low. With `long_press_ms` 0, no press is a long one.

### `Button::poll`

```rust
pub fn poll(&mut self, now_us: u64) -> Result<Option<Event>, P::Error>
```

Looks at the pin. `now_us` is any clock in microseconds that never goes back.

### `Button::is_pressed`

```rust
pub fn is_pressed(&self) -> bool
```

As of the last `poll`, without the bouncing.

**Package `auris-gpio-led`**

## `Led`

```rust
pub struct Led<P> { /* private */ }
```

A light on a pin, on or off.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/drivers/gpio-led/src/lib.rs#L8)

### `Led::new`

```rust
pub fn new(output: P, active_low: bool) -> Result<Self, P::Error>
```

Switches it off. `active_low` if on means low.

### `Led::set`

```rust
pub fn set(&mut self, on: bool) -> Result<(), P::Error>
```

Switches it on with `true`, and off with `false`.

### `Led::is_on`

```rust
pub fn is_on(&self) -> bool
```

What the last `set` without an error did. Nothing measures the light itself.

**Package `auris-mock-indicator`**

## `Indicator`

```rust
pub struct Indicator<P: OutputPin>(/* private */);
```

A light that stands for a pump or a valve on a test bench. It goes off when the program drops it.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/drivers/mock-indicator/src/lib.rs#L13)

### `Indicator::new`

```rust
pub fn new(output: P, active_low: bool) -> Result<Self, P::Error>
```

Switches it off. `active_low` if on means low.

### `Indicator::set`

```rust
pub fn set(&mut self, on: bool) -> Result<(), P::Error>
```

Switches it on with `true`, and off with `false`.

### `Indicator::is_on`

```rust
pub fn is_on(&self) -> bool
```

What the last `set` without an error did.

**Package `auris-vl53l0x`**

## `Vl53l0x`

```rust
pub struct Vl53l0x<B> { /* private */ }
```

The distance sensor on an I2C bus.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/drivers/vl53l0x/src/lib.rs#L92)

### `Vl53l0x::new`

```rust
pub const fn new(bus: B) -> Self
```

Does nothing on the bus yet.

### `Vl53l0x::measure`

```rust
pub fn measure(&mut self, delay: &mut impl DelayNs) -> Result<Distance, Error<B::Error>>
```

Measures once, and takes about 40 ms. Waits half a second at most, and whatever `bus` allows
for each transfer. It asks for everything again each time, so a sensor that lost its power or
was plugged in later works at the next call.

## `Error`

```rust
pub enum Error<E> {
    /// The bus failed, or nothing answered at the address.
    Bus(E),
    /// Something else has the address. This is what it says it is.
    WrongModel(u8),
    /// It does not take its last result back, so a new one could not be told from it.
    NotReady,
    /// It started and did not finish within half a second.
    Timeout,
    /// It measured, and got no distance.
    NoDistance(Reason),
}
```

Why there is no distance.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/drivers/vl53l0x/src/lib.rs#L65)

## `ADDRESS`

```rust
pub const ADDRESS: u8 = 0x29;
```

The sensor has this address after each reset. This driver does not change it.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/drivers/vl53l0x/src/lib.rs#L30)

**Package `auris-adc-voltage`**

## `Scale`

```rust
pub struct Scale { /* private */ }
```

How the voltage on the pin becomes the one that is wanted.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/drivers/adc-voltage/src/lib.rs#L25)

### `Scale::new`

```rust
pub const fn new(upper_ohms: u32, lower_ohms: u32, calibration: Option<[Point; 2]>) -> Self
```

The resistor from the voltage to the pin, the one from the pin to ground, and two points of
a calibration, the lower one first. Without resistors, `upper_ohms` is 0 and `lower_ohms` is
anything else.

**Panics.** If `lower_ohms` is 0, or the reported voltages of the calibration do not rise.

### `Scale::measure`

```rust
pub fn measure<E>(&self, mut read: impl FnMut() -> Result<u16, E>) -> Result<Voltage, E>
```

Takes the average of several readings of the pin in millivolts. One that fails ends it with
that error, because an average of the others could be wrong.

### `Scale::voltage`

```rust
pub const fn voltage(&self, sum: u64) -> Voltage
```

`sum` is that of `READINGS` readings in millivolts.

## `Point`

```rust
pub type Point = (u32, u32);
```

In millivolts: what a program reported without a calibration, and what was really there.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/drivers/adc-voltage/src/lib.rs#L13)

## `READINGS`

```rust
pub const READINGS: u32 = 16;
```

How often `Scale::measure` reads the pin.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/drivers/adc-voltage/src/lib.rs#L10)
