# auris-direction-pwm

Direction and independent PWM speed output. This driver implements `actuator.direction_pwm.v1` for the Auris SDK.

## Example

Add the device to the board file selected in `auris.toml` and run `auris build`. GPIO numbers are illustrative.

```toml
[devices.drive]
driver = "auris-motor"
type = "brushed"
controller = "direction-pwm"
controller_version = "0.1.0-preview.1"
bind = { direction = 18, output = 19 }
```

```rust
board.drive.set_speed(35)?;
board.drive.start()?;
```

`set_speed(0..=100)` changes PWM duty. The default is zero. `reverse()` turns PWM off before toggling direction, then restores duty. Where a drive needs time to stop, request stop and wait for the required interval before reversing. `frequency_hz` defaults to 20000. `active_low` applies only to PWM.

In background mode a successful command enters the queue. Inspect `status()?.last_error` and `status()?.fault` for the execution result. In manual mode call `board.update_drive(&cx)?` regularly. Missing updates can delay shutdown.

## Verification

Software preview with simulated signals. Physical controller behavior remains unverified.
Use an appropriate power stage and independent protection. The example uses logic outputs only.
This driver needs no heap. The 256-byte stack allowance is provisional.
Check the firmware build report for actual resource consumption.
