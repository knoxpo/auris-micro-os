# auris-pwm-output

Variable duty for a one-way PWM controller. This driver implements `actuator.pwm.v1` for the Auris SDK.

## Example

Add the device to the board file selected in `auris.toml` and run `auris build`. GPIO numbers are illustrative.

```toml
[devices.drive]
driver = "auris-motor"
type = "dc"
controller = "pwm-output"
controller_version = "0.1.0-preview.1"
bind = { output = 18 }
```

```rust
board.drive.set_speed(35)?;
board.drive.start()?;
```

Controls a one-way power stage. `set_speed(0..=100)` sets duty and starts at zero until commanded. Set `frequency_hz` for the controller, default 20000. Set `active_low = true` for inverted PWM. Duty is a command, not a measurement of speed.

In background mode a successful command enters the queue. Inspect `status()?.last_error` and `status()?.fault` for the execution result. In manual mode call `board.update_drive(&cx)?` regularly. Missing updates can delay shutdown.

## Verification

Software preview with simulated signals. Physical controller behavior remains unverified.
Use an appropriate power stage and independent protection. The example uses logic outputs only.
This driver needs no heap. The 256-byte stack allowance is provisional.
Check the firmware build report for actual resource consumption.
