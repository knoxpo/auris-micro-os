# auris-servo

Positional or continuous-rotation RC servo control. This driver implements `actuator.pulse.v1` for the Auris SDK.

## Example

Add the device to the board file selected in `auris.toml` and run `auris build`. GPIO numbers are illustrative.

```toml
[devices.drive]
driver = "auris-motor"
type = "servo"
controller = "servo"
controller_version = "0.1.0-preview.1"
bind = { output = 18 }
```

```rust
board.drive.set_angle(90)?;
board.drive.start()?;
```

Set `frequency_hz` for the servo, default 50. Positive pulse widths default to 1000, 1500 and 2000 microseconds. Use `calibrate(low_us, center_us, high_us)` on a stopped, manually owned controller to match the device.

`set_angle(0..=180)` selects positional control. Stop disables the pulse train. `set_speed(0..=100)` selects continuous rotation. `reverse()` changes direction only in continuous mode and stop resets the speed to neutral. Select the operation appropriate to the physical servo. There is no automatic identification or position measurement.

In background mode a successful command enters the queue. Inspect `status()?.last_error` and `status()?.fault` for the execution result. In manual mode call `board.update_drive(&cx)?` regularly. Missing updates can delay shutdown.

## Verification

Software preview with simulated signals. Physical controller behavior remains unverified.
Use an appropriate power stage and independent protection. The example uses logic outputs only.
This driver needs no heap. The 256-byte stack allowance is provisional.
Check the firmware build report for actual resource consumption.
