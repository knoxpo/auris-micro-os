# PWM output

For a fan, a servo or a light. [PWM](/docs/sdk/devices.md#pwm) shows it in use.

To install, connect and configure it, see the page of [the PWM output](/docs/drivers/catalog/pwm.md).

## `PwmOutput`

```rust
pub struct PwmOutput(/* private */);
```

An output that is on for a part of each period, such as for a fan, a servo or the brightness of a
light. Use it with the trait `SetDutyCycle` of `embedded-hal`:

```rust
use auris::embedded_hal::pwm::SetDutyCycle;

board.fan.set_duty_cycle_percent(40)?;
```

It is off at first, once the program drops it, and after a panic. A new duty counts from the next
period on, except for 0, which is off at once. More than the maximum is the maximum, and that is on
all the time.

If the program hangs, the output goes on. Nothing here makes it safe to connect something that can
hurt somebody: a heater or a motor needs a protection of its own.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/wiring/pwm.rs#L24)

### `PwmOutput::frequency_millihertz`

```rust
pub const fn frequency_millihertz(&self) -> u32
```

The real frequency, in thousandths of 1 Hz. It is at most 0.2 % beside the one in the board
file, as far as the crystal of the board is right.

**Returns** `u32`

Such as 25,000,000 for 25 kHz.

The other calls are those of `SetDutyCycle`:

| Call | What it does |
|---|---|
| `max_duty_cycle()` | The number that means always on |
| `set_duty_cycle(duty)` | Is on for `duty` of `max_duty_cycle()` |
| `set_duty_cycle_percent(percent)` | From 0 to 100 |
| `set_duty_cycle_fraction(num, denom)` | Is on for `num` of `denom` |
| `set_duty_cycle_fully_on()`, `set_duty_cycle_fully_off()` | Always on, always off |
