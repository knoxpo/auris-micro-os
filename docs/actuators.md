# Pump and motor preview

An application works with `board.water` or `board.axis`. The board file selects the electrical
controller, the pins and, optionally, an exact version. Changing from a relay to a bridge changes
the board file. Code that uses operations common to both controllers can stay the same.

This preview targets ESP32-WROOM-32 on Nano, Lite with 512 KB or 1 MB, and Micro. It has been
tested with simulated signals and firmware builds. It has **no physical controller or calibration
validation**. GPIO and PWM outputs are logic signals for a suitable external interface. Never power
a motor, pump or solenoid from a GPIO. Use independent protection, a defined inactive state through
reset and an independent means of stopping the load. Software polling cannot guarantee shutdown.

## Build a project

Use the `auris` command and OS from the same revision. Follow the
[registry setup](https://github.com/knoxpo/auris-packages#set-up-a-computer) once, using a checkout
containing the previews. If it lives outside `~/auris-packages`, set `AURIS_CHECKOUT` to that
absolute path and set Cargo's `source.checkout.local-registry` to the same folder. The logical
registry is `auris-private`. Keep the configured sparse index address even for offline builds.

From this OS checkout, with the Phase 5 development toolchains installed, run

```sh
cargo build --locked --target-dir target/host -p auris-cli
export PATH="$PWD/target/host/debug:$PATH"
os=$PWD
cd ..
auris new station --os-path "$os" --profile micro --target esp32-wroom-32
cd station
```

Append these sections to `boards/station.toml`. The values illustrate a configuration for
compilation. They do not describe measured hardware.

```toml
[devices.water]
driver = "auris-pump"
type = "peristaltic"
controller = "drv8833"
controller_version = "0.1.0-preview.1"
bind = { in1 = 18, in2 = 19, flow = 32, pressure = 34, level = 33 }
calibration = { pulses_per_litre = 450, pressure_pa_per_mv = 200, max_pressure_pa = 200000 }

[devices.axis]
driver = "auris-motor"
type = "stepper"
controller = "a4988"
bind = { step = 21, direction = 22, enable = 23 }
```

Put the following in `src/main.rs`. It makes no movement requests. The default service starts
with the application and owns the pins. Keep `auris::board!()` at the crate root.

```rust
#![no_std]
#![no_main]

use auris::{Duration, ThreadCx, println};

auris::board!();

#[auris::main(priority = 5, stack = 8192)]
fn main(cx: ThreadCx) -> ! {
    let mut b = board::Board::take().unwrap();
    b.water.stop().unwrap();
    b.axis.stop().unwrap();
    loop {
        if let Ok(status) = b.water.status() {
            println!("pump running = {}", status.running);
        }
        cx.sleep(Duration::from_millis(100));
    }
}
```

Run `auris build`. Look for `water` and `axis` in the report. The JSON in
`target/auris/report.json` includes `actuators`, package attribution and budgets. Commit
`Cargo.toml`, `Cargo.lock`, `.auris/drivers/Cargo.toml` and `.auris/drivers/src/lib.rs` with the
board, settings, calibration and program. Use `auris build --locked` in CI.

## Choosing a controller

`controller` names a package without its `auris-` prefix. Each controller is independently
versioned. The links lead to wiring examples and controller-specific limits. The names in
parentheses are optional bindings.

| Controller | Wiring profile | Bindings | Use |
|---|---|---|---|
| [switched](../packages/controllers/switched), [relay](../packages/controllers/relay), [solenoid](../packages/controllers/solenoid) | `switched` | `output` | On/off control |
| [pwm-output](../packages/controllers/pwm-output) | `pwm` | `output` | Variable duty |
| [direction-pwm](../packages/controllers/direction-pwm) | `direction_pwm` | `direction`, `output` | Reversible drive |
| [l298n](../packages/controllers/l298n), [tb6612fng](../packages/controllers/tb6612fng) | `bridge` | `in1`, `in2`, `enable`, (`standby`, `fault`) | Direction, duty and braking |
| [drv8833](../packages/controllers/drv8833) | `dual_pwm` | `in1`, `in2`, (`fault`) | Dual PWM bridge |
| [step-dir](../packages/controllers/step-dir), [a4988](../packages/controllers/a4988), [drv8825](../packages/controllers/drv8825), [tmc2209](../packages/controllers/tmc2209) | `step_dir` | `step`, `direction`, (`enable`, `fault`) | Step count, rate and acceleration |
| [esc](../packages/controllers/esc), [servo](../packages/controllers/servo) | `pulse` | `output` | Forward-only BLDC ESC or positional/continuous servo |

- Optional pump `type` values are `peristaltic`, `dosing`, `centrifugal`, `submersible`,
  `diaphragm`, `gear` and `solenoid`. Motors accept `dc`, `brushed`, `stepper`, `bldc` and
  `servo`. The type checks compatibility. The controller determines the signals.
- `active_low` is available on switched, PWM and direction/PWM outputs. `frequency_hz` defaults
  to 20,000 for duty control and 50 for pulse commands. The board checks the PWM channel and
  timer allocations along with the other [board resources](board-files.md#checks).
- For A4988 and DRV8825, bind all of `ms1`, `ms2` and `ms3` to use `microsteps`. Otherwise
  configure the physical mode externally. Steps count input pulses. The encoder count is separate.
- The TMC2209 also accepts `uart = "uart1"` in `bind` with a dedicated TX/RX bus. The generated
  `board.axis_uart` gives access to a separately owned transport. Use the
  [UART API](../packages/controllers/tmc2209#uart-register-access) for checked current and
  microstep configuration, load and diagnostic registers. This is a separate explicit operation
  while motion is disabled. The board file alone makes no register writes. BLDC commutation
  requires an external ESC.

## Operating the device

The [pump](../packages/auris-pump) and [motor](../packages/auris-motor) SDKs provide `start`,
`stop`, `run_for_ms`, `status` and `clear_fault`. Additional methods follow the controller's Rust
traits. For example, `set_speed(40)` is available on the PWM output and fails to compile on the
relay. `reverse`, `brake`, `set_angle`, `set_step_rate`, `set_acceleration` and `move_steps`
also require a compatible controller. Start with zero commanded PWM speed and set a nonzero
speed before requesting motion. Stop clears the ESC and continuous servo speed. Inspect faults
and correct their cause before clearing them. Clearing a fault leaves the device stopped.

The default background mode takes one `MAX_APP_THREADS` slot, priority 24 and a stack of
4096 bytes plus 512 per device. It services up to one command per device per cycle. Each queue
holds eight commands. Stop takes priority and discards outstanding commands. A successful call
means the command was accepted. Check `status()?.fault` and `status()?.last_error` for execution
failures. Reading status consumes the last command error. Handle `Busy` and `QueueFull`.
The worker normally sleeps until the earliest step edge or one millisecond, whichever comes
first. Higher-priority work, I/O and ADC contention can delay all devices. Verify actual rates
and fault response under load.

To own the devices directly and optionally enable checked runtime dispatch, add this table
to `auris.toml`. The two settings are independent.

```toml
[services.actuators]
mode = "manual"       # or "background"
runtime = true        # defaults to false
```

Manual mode omits the worker and queues. In a thread, call `b.update_water(&cx)?` and
`b.update_axis(&cx)?` before the first command and regularly thereafter. Timed commands begin
counting on the first update after the command. An update emits at most one step transition.
Use `next_edge_us()` to schedule updates. Manual `status()` returns a snapshot directly.
`controller_mut()` allows controller-specific setup while stopped. With `runtime = true`,
`b.axis.runtime()` returns a borrowed `dyn Device` with `capabilities()` and checked `execute`.
Unsupported commands return `Error::Unsupported`. The runtime interface cannot load another
controller after the build.

## Calibration and feedback

`calibration` can also name a project-relative TOML file with `schema = 1` and the calibration
keys at the top level. Measure these values on the actual installation.

- `full_flow_ml_min` estimates delivery by elapsed time and commanded duty. `steps_per_ml`
  converts a stepper dose to pulses. `dispense_ml` requests a dose. `set_flow_ml_min` selects
  a target on variable drives. Estimated and measured microlitres are separate status fields.
- Bind `flow` and calibrate `pulses_per_litre` to meter actual pulses. The pump uses measured
  volume for a metered dose and adjusts variable drives in bounded increments. `no_flow_ms`
  and `stale_ms` set the observation limits. Sparse pulses and fluid inertia limit precision.
- `level` is an active-low input. `pressure` needs ADC1, `pressure_pa_per_mv` and
  `max_pressure_pa`. `pressure_zero_mv` is optional. A missing pressure reading or a value
  below the configured zero invalidates the reading. Low level indicates dry-run risk.
  Excess pressure without measured flow can indicate blockage. Missing pulses alone cannot
  distinguish the cause.
- `encoder` on a motor and `flow` on a pump each reserve one of eight ESP32 pulse counters.
  They count rising edges, without quadrature direction. The input filter is 10 µs. Poll
  within 500 ms for counter integrity, and faster for actual motion and sensor deadlines.
  See the [ESP32 Technical Reference Manual, PCNT](https://documentation.espressif.com/esp32_technical_reference_manual_en.pdf)
  and the [feedback package](../packages/sensors/auris-feedback).

## How the build selects code

1. `auris build` validates the board, reads the configured local registry index and chooses
   a previously locked release or the highest compatible advertised version for each model.
   To switch versions, set `controller_version` to an exact release and rebuild unlocked.
   Two devices sharing a controller must agree on the version. Synchronize the registry checkout
   to obtain newer releases. Builds do not pull remote changes.
2. The CLI appends one `auris_drivers` path dependency. Its private generated crate contains
   only exact SDK, controller and sensor selections and reexports them for `board!`. Repeated
   selections share a dependency and required features. After the last actuator is removed
   the helper has no dependencies. A project that never selects one gets no helper.
3. The CLI checks source, archive checksums, driver metadata and the resolved graph before
   compiling. The generated dependency tree cannot introduce host build scripts or procedural
   macros. Resolution errors restore staged edits. Locally edited generated files are refused.
   Locked builds require the committed selection. `flash --no-build` checks wiring and the lock.
4. A new controller can reuse an existing profile without an OS change. Publish `auris-<model>`
   with ADI 1, `provides = ["actuator.<wiring>.v1"]` and the corresponding typed bindings.
   Implement the [drive contract](../packages/auris-actuator-core) and match the profile's
   [constructor](../tools/board/src/module/actuator.rs). If the pins are ambiguous, give the
   board an explicit `wiring` such as `"switched"`. New electrical protocols require a new
   profile. Package metadata is checked against the actual manifest and Rust checks the API.

Run `scripts/actuator_test.sh` for a disposable publication and fresh ESP32 application test.
Pass a local registry Git checkout as its argument to exercise that checkout's committed archives.
The test compares all compiled preview packages with the board selection, checks the profile
budgets and runs firmware in Espressif QEMU when installed. It never flashes hardware.

### Preview build measurements

The integration test above built a DRV8833 pump with pressure, level and flow inputs alongside
an A4988 axis. These are whole firmware sizes in bytes, including the 8192-byte application
stack in the RAM figure. See the script for the exact commands exercised. Different operations
can change the amount of code retained by the linker.

| Layout | Mode | Program | Slot limit | Main data RAM | Bootloader |
|---|---|---:|---:|---:|---:|
| Nano 256 KB | Background | 59,744 | 192,512 | 22,736 | 27,712 |
| Lite 512 KB | Background | 64,560 | 192,512 | 24,784 | 30,800 |
| Lite 1 MB | Background | 64,560 | 454,656 | 24,784 | 30,816 |
| Micro | Background | 64,016 | 720,896 | 24,784 | 30,800 |
| Micro | Manual with runtime dispatch enabled | 61,008 | 720,896 | 19,344 | 30,800 |

In the same Micro project, the empty template built to 42,224 bytes before selection and again
after all devices were removed. Neither build compiled an actuator package from the registry.
The single relay project compiled the motor SDK, core, controller I/O and relay packages.
It compiled no other preview package. Its firmware occupied 43,680 bytes.
