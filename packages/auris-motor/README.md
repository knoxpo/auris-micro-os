# auris-motor

Typed, heap-free motor control for Auris. The controller package implements the signal protocol.
An application gets a board field already bound to the configured pins. For example, a stepper
using an A4988 can be declared with the following board section.

```toml
[devices.conveyor]
driver = "auris-motor"
type = "stepper"
controller = "a4988"
bind = { step = 25, direction = 26 }
```

```rust
board.conveyor.set_step_rate(200)?;
board.conveyor.set_acceleration(100)?;
board.conveyor.move_steps(800)?;
```

Steps are controller pulses. Set the microstep mode to match your calibration. The motion
profile uses integer steps per second and steps per second squared. A zero acceleration setting
selects a constant rate. The scheduler brakes approaching the final step and never emits catch-up
bursts. The actual rate depends on polling and controller response. Check the measured rate
before relying on it.

## Operations and features

- All devices expose `start`, `stop`, `run_for_ms`, `status` and `clear_fault`. PWM devices
  start with zero commanded speed until `set_speed(0..=100)` is requested.
- Reversible and braking drives expose `reverse` and `brake`. A moving stepper refuses reversal.
  While a bridge is actively braking, `status.braking` remains true. Continue manual updates
  for fault monitoring and call `stop` to release the brake.
  Servo controllers expose `set_angle` in degrees. Controller-specific configuration is
  available through `controller_mut` on a stopped, manually owned motor.
- `feedback` records the cumulative encoder count. In manual mode a pair of samples can
  also report signed edges per second. A single pulse input only measures increasing counts.
  The commanded step position and measured encoder count are separate.
- `background` uses the shared Auris worker. A command returning success has been queued.
  Inspect `status()?.last_error` and `status()?.fault` to observe execution. Stop has priority.
- In manual mode, call the generated `board.update_conveyor(&cx)?` regularly during motion.
  The first update starts timing. A missed deadline may fault the device. Without updates
  the software cannot supervise the hardware.
- `runtime` exposes `runtime()` to operate on heterogeneous drives with capability checks.

## Verification

Preview tested with simulated signals. No physical motor has been verified. Use external power
electronics, interlocks and independent shutdown appropriate to the hardware. Check the build
report for measured code size and RAM costs. Both execution modes use static storage.
