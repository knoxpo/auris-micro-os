# auris-l298n

Speed, direction and braking for one L298N channel. This driver implements `actuator.bridge.v1` for the Auris SDK.

## Example

Add the device to the board file selected in `auris.toml` and run `auris build`. GPIO numbers are illustrative.

```toml
[devices.drive]
driver = "auris-motor"
type = "brushed"
controller = "l298n"
controller_version = "0.1.0-preview.1"
bind = { in1 = 18, in2 = 19, enable = 21 }
```

```rust
board.drive.set_speed(35)?;
board.drive.start()?;
```

One bridge uses direction inputs IN1 and IN2 and PWM on enable. A low enable requests coast. `brake()` drives equal inputs with enable high. `reverse()` disables PWM before changing direction. Default duty is zero and `frequency_hz` defaults to 20000. Optional `standby` controls an external active-high gate. Optional `fault` requires an active-low fault source. The chip has no dedicated fault output.

See the [ST L298 data sheet, Figure 8](https://www.st.com/resource/en/datasheet/l298.pdf) for the input states and braking limits.

In background mode a successful command enters the queue. Inspect `status()?.last_error` and `status()?.fault` for the execution result. In manual mode call `board.update_drive(&cx)?` regularly. Missing updates can delay shutdown.

## Verification

Software preview with simulated signals. Physical controller behavior remains unverified.
Use an appropriate power stage and independent protection. The example uses logic outputs only.
This driver needs no heap. The 256-byte stack allowance is provisional.
Check the firmware build report for actual resource consumption.
