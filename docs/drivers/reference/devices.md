# Devices in detail

A program cannot make a device itself. It gets each one from the [board module](/docs/sdk/board-module.md), with its pins already set up. [Devices](/docs/sdk/devices.md) shows them in use, and says that **no driver has been tried with a real part yet**.

## `Button`

```rust
pub struct Button {
    /// Should wake the chip from sleep. Nothing does that yet.
    pub wake: bool,
    /// May use the one edge interrupt of its group of pins. Nothing does that yet.
    pub edge_interrupt: bool,
}
```

Reports when it is pressed, held for long, and let go. A button that is held at the start does
nothing until it was let go once.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/wiring.rs#L55)

### `Button::POLL`

```rust
pub const POLL: Duration = Duration::from_millis(5);
```

Short enough for the bouncing of a contact.

### `Button::poll`

```rust
pub fn poll(&mut self, cx: &ThreadCx) -> Option<ButtonEvent>
```

Looks at the button without waiting. For a thread that watches several, or does other work:
call it every `POLL`. It cannot see a press that comes and goes between two
calls.

### `Button::next`

```rust
pub fn next(&mut self, cx: &ThreadCx, deadline: Deadline) -> Result<ButtonEvent, TimedOut>
```

Sleeps until something happens, and looks at the button every `POLL`.

### `Button::is_pressed`

```rust
pub fn is_pressed(&self) -> bool
```

As of the last look, without the bouncing.

Interactive on the website: Hold a button for longer or shorter, to see which events a thread gets. The settings are those of a board file that names none: 50 ms to be steady, and 1000 ms for a long press.

```rust
fn watch(cx: &ThreadCx, bell: &mut Button) {
    match bell.next(cx, Deadline::NEVER) {
        Ok(ButtonEvent::Pressed) => println!("pressed"),
        Ok(ButtonEvent::LongPressed) => println!("still pressed"),
        Ok(ButtonEvent::Released) => println!("let go"),
        Err(TimedOut) => println!("nothing happened"),
    }
}
```

## `ButtonEvent`

```rust
pub enum ButtonEvent {
    Pressed,
    /// Still held, after the time for a long press. Comes once, between the other two.
    LongPressed,
    Released,
}
```

What a button reports. `Pressed` comes first, and `Released` last.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/drivers/gpio-button/src/lib.rs#L12)

## `Light`

```rust
pub struct Light(/* private */);
```

A light, on or off. It is off at first, and after a panic. While the chip resets, only a resistor on the board can keep it off.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/wiring.rs#L112)

### `Light::set`

```rust
pub fn set(&mut self, on: bool)
```

Switches it on with `true`, and off with `false`.

### `Light::is_on`

```rust
pub fn is_on(&self) -> bool
```

What was set last. Nothing measures the light itself.

## `Indicator`

```rust
pub struct Indicator(/* private */);
```

A light that stands for a pump or a valve on a test bench. It is only for a light: nothing here makes it safe to connect a real one. It works like `Light`, and it is also off once the program drops it.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/wiring.rs#L132)

### `Indicator::set`

```rust
pub fn set(&mut self, on: bool)
```

Switches it on with `true`, and off with `false`.

### `Indicator::is_on`

```rust
pub fn is_on(&self) -> bool
```

What was set last.

## `DistanceSensor`

```rust
pub struct DistanceSensor { /* private */ }
```

Measures how far away something is. Other devices can be on the same bus.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/wiring.rs#L155)

### `DistanceSensor::measure`

```rust
pub fn measure(&mut self, cx: &ThreadCx) -> Result<Reading<Distance>, DistanceError>
```

Measures once. The thread sleeps for about 40 ms, or half a second if the sensor stops
halfway, and as long as other threads use the bus. Without a sensor it fails at once, and
one that comes back works at the next call.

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
    /// How much of its own light the sensor got back. A small number is an uncertain distance. The
    /// unit is a million light particles in a second, divided by 128.
    pub signal: u16,
    /// Light from elsewhere, in the same unit.
    pub ambient: u16,
}
```

What the sensor measured.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/drivers/vl53l0x/src/lib.rs#L55)

## `DistanceError`

```rust
pub type DistanceError = auris_vl53l0x::Error<I2cError>;
```

Why there is no distance.

[Devices](/docs/sdk/devices.md#a-distance) lists all of them. If the sensor measured and got no distance, the error has a `NoDistance` with the reason.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/wiring.rs#L151)

## `NoDistance`

```rust
pub enum NoDistance {
    /// Too little light came back: nothing there, too far, or too dark.
    WeakSignal,
    /// The answer does not fit one distance.
    Unclear,
    TooClose,
    TooFar,
    /// The sensor found a fault in its own light source.
    Fault,
    /// A number that only ST knows.
    Other(u8),
}
```

Why the sensor measured and got no distance.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/drivers/vl53l0x/src/lib.rs#L79)

## `VoltageInput`

```rust
pub struct VoltageInput { /* private */ }
```

A voltage, such as that of a battery, on the pin itself or behind two resistors.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/wiring.rs#L180)

### `VoltageInput::measure`

```rust
pub fn measure(&mut self, cx: &ThreadCx) -> Result<Reading<Voltage>, AnalogError>
```

Reads the pin 16 times and takes the average. If one of them fails, there is no voltage: for
example, the pin has to be between 0.15 and about 2.2 V.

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
    /// Corrected with measurements on this board. If not, resistors and ADC can both be several
    /// percent off.
    pub calibrated: bool,
}
```

A voltage, and not how full a battery is.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/drivers/adc-voltage/src/lib.rs#L16)

## `AnalogError`

```rust
pub enum AnalogError {
    /// The noise source of the random numbers has the ADC.
    InUse,
    /// The ADC did not answer.
    NoResult,
    /// Close to 0 V, below what the ADC can tell.
    TooLow,
    /// Above about 2.2 V, where readings are no longer proportional to the voltage.
    TooHigh,
}
```

Why there is no voltage.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/ports/esp32/kernel/src/adc.rs#L14)

## `Reading`

```rust
pub struct Reading<T> {
    pub value: T,
    pub at: Instant,
}
```

What a sensor measured, and when it was done. How old it may be is for the program to say.

`value` is a `Distance` or a `Voltage`.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/wiring.rs#L27)

## `I2cDevice`

```rust
pub struct I2cDevice {
    pub bus: I2cBus,
    pub address: u8,
}
```

A device on a bus, for a driver that the program brings. Other devices can be on the same bus,
also in other threads:

```rust
let mut i2c = board.clock.bus.in_thread(&cx);
i2c.write(board.clock.address, &[0])?;
```

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/wiring.rs#L40)

**Buses.** Several devices can share one bus. These are what a driver of your own talks to.

## `I2cBus`

```rust
pub struct I2cBus { /* private */ }
```

A bus for any number of devices and threads. Copies are the same bus.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/ports/esp32/kernel/src/i2c.rs#L72)

### `I2cBus::new`

```rust
pub const fn new(bus: Bus, clock: Pin, data: Pin, config: Config) -> Self
```

Changes nothing on the pins yet. Only one per controller, and nothing else may use the
controller: a transfer on a second one, with other pins or another speed, panics. In a
constant, wrong pins do not compile.

**Panics.** If both lines are on one pin, or on one that is only an input.

The board module calls it, so a program does not have to.

### `I2cBus::in_thread`

```rust
pub const fn in_thread<'a>(&self, cx: &'a ThreadCx) -> ThreadBus<'a>
```

The bus for drivers that take the `embedded-hal` trait, in this thread.

## `ThreadBus`

```rust
pub struct ThreadBus<'a> { /* private */ }
```

A `I2cBus` in one thread. A transaction waits until those of other threads are done, and
nothing comes in between its operations. The thread sleeps meanwhile.

Between two transactions, others can use the bus. A device does not notice that, but the
program has to make sure that only one thread at a time talks to the same device.

It has the calls of the trait `I2c` of `embedded-hal`: `read`, `write`, `write_read` and `transaction`.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/ports/esp32/kernel/src/i2c.rs#L118)

## `I2cError`

```rust
pub enum I2cError {
    /// No device answers to this address.
    NoDevice,
    /// The device did not accept a byte.
    Refused,
    /// The data line was low when it should have been high.
    ArbitrationLost,
    /// The clock was low for too long, or the controller did not finish in time.
    Timeout,
    /// Something holds the clock line low, and only it can let go.
    ClockStuck,
    /// Something holds the data line low, and clocking did not help.
    DataStuck,
    /// The address has more than 7 bits. Nothing was sent.
    Address,
    /// Reading no bytes at all is not possible in I2C. Nothing was sent.
    EmptyRead,
    /// The controller reported the end, but bytes are missing.
    Incomplete,
}
```

Why a transfer on a bus failed.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/ports/esp32/chip/src/i2c.rs#L83)

**Pins.** The devices above are made of these. They are public so that the board module can name them. A program has [no way to a pin by its number](/docs/sdk/board-module.md#no-pins-by-number).

## `Input`

```rust
pub struct Input(/* private */);
```

A pin as an input.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/ports/esp32/chip/src/pin.rs#L407)

### `Input::new`

```rust
pub fn new(pin: Pin, pull: Pull) -> Self
```

**Panics.** As `Pin::input` does.

`pull` says what the pin reads while nothing drives it.

## `Output`

```rust
pub struct Output(/* private */);
```

A pin as an output.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/ports/esp32/chip/src/pin.rs#L433)

### `Output::new`

```rust
pub fn new(pin: Pin, high: bool) -> Self
```

`high` is the level that switches off what is connected. A panic goes back to it.

**Panics.** As `Pin::output` does.

## `Pull`

```rust
pub enum Pull {
    None,
    Up,
    Down,
}
```

A weak resistor inside the chip, up or down, or none.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/ports/esp32/chip/src/pin.rs#L9)

## `AnalogPin`

```rust
pub struct AnalogPin(/* private */);
```

A pin that measures voltages. There is no digital input or output on it.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/ports/esp32/kernel/src/adc.rs#L27)

### `AnalogPin::new`

```rust
pub const fn new(pin: Pin) -> Self
```

Changes nothing on the pin yet. In a constant, a wrong pin does not compile.

**Panics.** If the pin is not on ADC1.

### `AnalogPin::millivolts`

```rust
pub fn millivolts(&mut self, cx: &ThreadCx) -> Result<u16, AnalogError>
```

Measures the voltage on the pin once, from 0.15 to about 2.2 V. Takes some 10 microseconds,
after those of other threads. The pin has no pull.

How exact this is has not been measured yet. If the factory has not stored how this chip
measures, it can be 10 % off.
