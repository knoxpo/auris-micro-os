# auris-relay

Active-high or active-low relay control. This driver implements `actuator.switched.v1` for the Auris SDK.

## Example

Add the device to the board file selected in `auris.toml` and run `auris build`. GPIO numbers are illustrative.

```toml
[devices.drive]
driver = "auris-pump"
type = "submersible"
controller = "relay"
controller_version = "0.1.0-preview.1"
bind = { output = 18 }
```

```rust
board.drive.run_for_ms(3000)?;
```

Controls a relay module through a logic output. Use `active_low = true` for inverted modules. Set operating intervals appropriate for the relay. The API exposes on/off commands only, without PWM.

In background mode a successful command enters the queue. Inspect `status()?.last_error` and `status()?.fault` for the execution result. In manual mode call `board.update_drive(&cx)?` regularly. Missing updates can delay shutdown.

## Verification

Software preview with simulated signals. Physical controller behavior remains unverified.
Use an appropriate power stage and independent protection. The example uses logic outputs only.
This driver needs no heap. The 256-byte stack allowance is provisional.
Check the firmware build report for actual resource consumption.
