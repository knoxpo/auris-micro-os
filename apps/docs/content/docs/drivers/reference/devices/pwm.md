---
description: An output that is on for a part of each period.
branch: main
code:
  - tools/board/src/drivers.rs
  - crates/auris/src/wiring/pwm.rs
---

# PWM output

For a fan, a servo or a light. [PWM](../../../sdk/devices.md#pwm) shows it in use.

To install, connect and configure it, see the page of [the PWM output](../../catalog/pwm.md).

::api crates/auris/src/wiring/pwm.rs PwmOutput
- frequency_millihertz.returns: Such as 25,000,000 for 25 kHz.

The other calls are those of `SetDutyCycle`:

| Call | What it does |
|---|---|
| `max_duty_cycle()` | The number that means always on |
| `set_duty_cycle(duty)` | Is on for `duty` of `max_duty_cycle()` |
| `set_duty_cycle_percent(percent)` | From 0 to 100 |
| `set_duty_cycle_fraction(num, denom)` | Is on for `num` of `denom` |
| `set_duty_cycle_fully_on()`, `set_duty_cycle_fully_off()` | Always on, always off |
