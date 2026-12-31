# Pulse input

For a remote control, a fan or an ultrasonic sensor. [Pulses](/docs/sdk/devices.md#pulses) shows it in use.

To install, connect and configure it, see the page of [the pulse input](/docs/drivers/catalog/pulse-input.md).

## `PulseInput`

```rust
pub struct PulseInput(/* private */);
```

Measures how long a pin is high and low. The hardware does that, so interrupts and other threads
change nothing. Pulses below 1 us are taken for noise and ignored.

Between two calls, nothing is measured. A signal that has already begun looks like a shorter one,
so a program has to check what it gets.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/wiring/pulse.rs#L16)

### `PulseInput::capture`

```rust
pub fn capture<'b>(
    &mut self,
    cx: &ThreadCx,
    buffer: &'b mut [Pulse],
    deadline: Deadline,
) -> Result<&'b [Pulse], PulseError>
```

Waits for one signal and returns its levels, the first one after its first edge. A signal is
over when the level has not changed for `longest_us` of the board file. That last level is not
among them, so there are none if the level changed once and stayed.

The deadline is for the whole signal and its end. The thread sleeps meanwhile. If pulses were
lost, there is an error and not a part of the signal.

**Parameters**

| Name | Type | What it is |
|---|---|---|
| `cx` | `&ThreadCx` | The context of this thread, which sleeps meanwhile. |
| `buffer` | `&'b mut [Pulse]` | Room for the levels. A signal with more of them is `PulseError::TooLong`. |
| `deadline` | `Deadline` | When to give up. |

**Returns** `Result<&'b [Pulse], PulseError>`

The part of `buffer` that was filled.

### `PulseInput::measure`

```rust
pub fn measure(&mut self, cx: &ThreadCx, deadline: Deadline) -> Result<Wave, PulseError>
```

Measures a signal that repeats, such as that of a fan or of PWM: the average of up to 127
periods. Each level has to be shorter than `longest_us` of the board file. Without one whole
period by the deadline, it is `PulseError::TimedOut`. The thread sleeps meanwhile.

**Parameters**

| Name | Type | What it is |
|---|---|---|
| `cx` | `&ThreadCx` | The context of this thread, which sleeps meanwhile. |
| `deadline` | `Deadline` | When to give up. |

**Returns** `Result<Wave, PulseError>`

The average of the periods.

```rust
fn fan(cx: &ThreadCx, input: &mut PulseInput) {
    match input.measure(cx, Deadline::at(cx.now() + Duration::from_millis(500))) {
        Ok(wave) => println!("{} Hz", wave.millihertz() / 1000),
        Err(error) => println!("no signal: {error:?}"),
    }
}
```

## `Pulse`

```rust
pub struct Pulse {
    pub high: bool,
    pub ns: u32,
}
```

How long a pin was high or low.

**Fields**

| Name | Type | What it is |
|---|---|---|
| `high` | `bool` | Whether it was high. |
| `ns` | `u32` | How long, in nanoseconds. |

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/ports/esp32/chip/src/pulse.rs#L30)

### `Pulse::us`

```rust
pub const fn us(self) -> u32
```

How long, in whole microseconds.

## `Wave`

```rust
pub struct Wave {
    pub high_ns: u32,
    pub low_ns: u32,
}
```

A signal that repeats, such as that of PWM. All times are averages.

**Fields**

| Name | Type | What it is |
|---|---|---|
| `high_ns` | `u32` | How long it is high in each period, in nanoseconds. |
| `low_ns` | `u32` | And how long it is low. |

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/ports/esp32/chip/src/pulse.rs#L46)

### `Wave::period_ns`

```rust
pub const fn period_ns(self) -> u32
```

From one rise to the next, in nanoseconds.

### `Wave::millihertz`

```rust
pub const fn millihertz(self) -> u32
```

The frequency, in thousandths of 1 Hz.

## `PulseError`

```rust
pub enum PulseError {
    TimedOut,
    TooLong,
}
```

Why there are no pulses.

**Variants**

| Name | What it is |
|---|---|
| `TimedOut` | Nothing came, it did not end, or it does not repeat. |
| `TooLong` | The signal had more levels than the buffer or the hardware holds, so some are lost. There can be 255 of them. |

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/ports/esp32/chip/src/pulse.rs#L67)
