# auris-a4988

A4988 STEP/DIR with microstep configuration. This driver implements `actuator.step_dir.v1` for the Auris SDK.

## Example

Add the device to the board file selected in `auris.toml` and run `auris build`. GPIO numbers are illustrative.

```toml
[devices.drive]
driver = "auris-motor"
type = "stepper"
controller = "a4988"
controller_version = "0.1.0-preview.1"
microsteps = 16
bind = { step = 18, direction = 19, enable = 21, ms1 = 22, ms2 = 23, ms3 = 25 }
```

```rust
board.drive.set_step_rate(100)?;
board.drive.move_steps(200)?;
```

Optional `enable` is active low. Optional `fault` needs an external active-low fault source. Supply all three mode pins and `microsteps` together, or omit them to use the board's fixed setting. Set 1, 2, 4, 8 or 16 subdivisions. A manually owned stopped controller with all three pins also exposes `set_microsteps`. Update the motion calibration whenever the subdivision changes.

See [Allegro's A4988 data sheet, Table 1](https://www.allegromicro.com/-/media/files/datasheets/a4988-datasheet.pdf).

A step is one rising edge. Actual timing depends on the scheduler and load. Check direction setup, pulse width and maximum rate against the controller. Without an enable pin, stopping pulses may leave the windings energized.

In background mode a successful command enters the queue. Inspect `status()?.last_error` and `status()?.fault` for the execution result. In manual mode call `board.update_drive(&cx)?` regularly. Missing updates can delay shutdown.

## Verification

Software preview with simulated signals. Physical controller behavior remains unverified.
Use an appropriate power stage and independent protection. The example uses logic outputs only.
This driver needs no heap. The 256-byte stack allowance is provisional.
Check the firmware build report for actual resource consumption.
