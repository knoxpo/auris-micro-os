# auris-drv8833

Direction, braking and fast-decay PWM for one DRV8833 channel. This driver implements `actuator.dual_pwm.v1` for the Auris SDK.

## Example

Add the device to the board file selected in `auris.toml` and run `auris build`. GPIO numbers are illustrative.

```toml
[devices.drive]
driver = "auris-pump"
type = "peristaltic"
controller = "drv8833"
controller_version = "0.1.0-preview.1"
bind = { in1 = 18, in2 = 19, fault = 32 }
```

```rust
board.drive.set_speed(35)?;
board.drive.start()?;
```

One channel uses two PWM outputs and optional active-low `fault` (nFAULT). `set_speed(0..=100)` sets duty, initially zero. `frequency_hz` defaults to 20000. The idle input stays low during PWM for fast decay. `reverse()` swaps inputs after turning the old one off. `stop()` drives both low and `brake()` requests both high. Each device owns its inputs. Do not assign the same nFAULT pin twice.

See the [TI DRV8833 data sheet, section 7.3.1](https://www.ti.com/lit/ds/symlink/drv8833.pdf).

In background mode a successful command enters the queue. Inspect `status()?.last_error` and `status()?.fault` for the execution result. In manual mode call `board.update_drive(&cx)?` regularly. Missing updates can delay shutdown.

## Verification

Software preview with simulated signals. Physical controller behavior remains unverified.
Use an appropriate power stage and independent protection. The example uses logic outputs only.
This driver needs no heap. The 256-byte stack allowance is provisional.
Check the firmware build report for actual resource consumption.
