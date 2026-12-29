# auris-pump

Pump controls for switched, PWM, reversible and stepper drives. The selected controller
provides the electrical interface. Configure the actual device's calibration, for example:

```toml
[devices.water]
driver = "auris-pump"
type = "peristaltic"
controller = "a4988"
bind = { step = 18, direction = 19 }

[devices.water.calibration]
steps_per_ml = 400
```

```rust
board.water.set_flow_ml_min(30)?;
board.water.dispense_ml(50)?;
```

These numbers illustrate the units. They must be measured for the pump, fluid, tubing, drive
settings and operating conditions. `set_flow_ml_min` selects the target. Start a continuous
run with `start`, or a finite run with `dispense_ml` or `run_for_ms`.

## Metering and protection

- `steps_per_ml` converts a dose to a step count. For a switched or variable-speed pump,
  `full_flow_ml_min` calibrates the time-based estimate at full output. For PWM the estimate
  assumes flow proportional to duty. Set a nonzero speed or target flow before dispensing.
  The ESC resets speed to zero on stop. Reapply the command before the next dose.
- Add `flow` to `bind` and set `pulses_per_litre` to use a physical meter. A dose ends at
  the measured volume threshold. `status().estimated_volume_ul` is a model estimate.
  `measured_volume_ul` and `measured_flow_ml_min` come only from a configured meter.
- A variable drive with a meter adjusts the command toward the target in bounded increments.
  Rate windows are at least 100 ms. Sparse pulses limit resolution. A meter cannot guarantee
  delivery precision, and feedback latency and residual flow can cause overshoot.
- The `level` binding signals a low reservoir. Configure a pressure input with
  `pressure_zero_mv`, `pressure_pa_per_mv` and `max_pressure_pa` where needed. High pressure
  with zero measured flow is reported as suspected blockage. Low level signals dry-run risk.
  No pulses alone report `NoFlow`. Missing or stale input reports `FeedbackLost`.
- `no_flow_ms` is the limit from start or the last observed meter pulse. `stale_ms` covers
  feedback sample age. Configure both for the actual installation. Clear a latched fault
  explicitly after resolving the cause. Clearing leaves the pump stopped.

## Scheduling and verification

The default worker owns the outputs. Queue acceptance does not guarantee execution.
Read `status()?.last_error` and `status()?.fault`. In manual mode call the generated
`board.update_water(&cx)?` before starting, then regularly to supervise motion and collect
samples. Timers begin at the first update. Use `runtime()` with the optional `runtime`
feature for checked dynamic commands.

Preview. Tests simulate flow, pressure, level, timing errors and controller faults. No physical
calibration or delivery accuracy has been verified. This is not a safety or medical controller.
Provide independent hardware shutdown. A hung thread cannot stop an active output.
The code is heap-free. See the build report for the specific firmware's memory usage.
