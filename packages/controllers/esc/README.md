# auris-esc

Calibrated RC pulse widths for a forward-only electronic speed controller. This driver implements `actuator.pulse.v1` for the Auris SDK.

## Example

Add the device to the board file selected in `auris.toml` and run `auris build`. GPIO numbers are illustrative.

```toml
[devices.drive]
driver = "auris-motor"
type = "bldc"
controller = "esc"
controller_version = "0.1.0-preview.1"
bind = { output = 18 }
```

```rust
board.drive.set_speed(0)?;
board.drive.start()?;
```

One-way, positive RC pulses for a separate electronic speed controller. No pulses are sent until start. The default 0 to 100 percent command spans 1000 to 2000 microseconds at 50 Hz. Set `frequency_hz` to match the controller. Use `calibrate(stopped_us, full_us)` on a stopped, manually owned controller for custom endpoints. This changes command scaling only.

Check the ESC's protocol, endpoints and arming sequence first. The application must meet any arming delay before raising speed. `stop()` returns to minimum after a start and dropping the controller disconnects the pulse train. Verify the ESC's independent signal loss behavior.

Stopping resets the requested speed to zero. Set speed or target flow again before dispensing another dose.

In background mode a successful command enters the queue. Inspect `status()?.last_error` and `status()?.fault` for the execution result. In manual mode call `board.update_drive(&cx)?` regularly. Missing updates can delay shutdown.

## Verification

Software preview with simulated signals. Physical controller behavior remains unverified.
Use an appropriate power stage and independent protection. The example uses logic outputs only.
This driver needs no heap. The 256-byte stack allowance is provisional.
Check the firmware build report for actual resource consumption.
