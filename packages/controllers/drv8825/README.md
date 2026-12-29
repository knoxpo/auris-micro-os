# auris-drv8825

DRV8825 STEP/DIR with microstep configuration and fault input. This driver implements `actuator.step_dir.v1` for the Auris SDK.

## Example

Add the device to the board file selected in `auris.toml` and run `auris build`. GPIO numbers are illustrative.

```toml
[devices.drive]
driver = "auris-motor"
type = "stepper"
controller = "drv8825"
controller_version = "0.1.0-preview.1"
microsteps = 32
bind = { step = 18, direction = 19, enable = 21, ms1 = 22, ms2 = 23, ms3 = 25, fault = 32 }
```

```rust
board.drive.set_step_rate(100)?;
board.drive.move_steps(200)?;
```

Optional `enable` and `fault` are active low. Supply `ms1`, `ms2`, `ms3` for MODE0, MODE1, MODE2 in that order, together with `microsteps`. Omit all four settings for fixed hardware selection. Set 1, 2, 4, 8, 16 or 32 subdivisions. A manually owned stopped controller with all three pins also exposes `set_microsteps`. Recalibrate when changing the subdivision.

See the [TI DRV8825 data sheet, Table 1](https://www.ti.com/lit/ds/symlink/drv8825.pdf).

A step is one rising edge. Actual timing depends on the scheduler and load. Check direction setup, pulse width and maximum rate against the controller. Without an enable pin, stopping pulses may leave the windings energized.

In background mode a successful command enters the queue. Inspect `status()?.last_error` and `status()?.fault` for the execution result. In manual mode call `board.update_drive(&cx)?` regularly. Missing updates can delay shutdown.

## Verification

Software preview with simulated signals. Physical controller behavior remains unverified.
Use an appropriate power stage and independent protection. The example uses logic outputs only.
This driver needs no heap. The 256-byte stack allowance is provisional.
Check the firmware build report for actual resource consumption.
