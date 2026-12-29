# auris-tmc2209

TMC2209 STEP/DIR with optional UART tuning and status. This driver implements `actuator.step_dir.v1` for the Auris SDK.

## Example

Add the device to the board file selected in `auris.toml` and run `auris build`. GPIO numbers are illustrative.

```toml
[buses.uart1]
type = "uart"
baud = 115200
bind = { tx = 17, rx = 16 }

[devices.drive]
driver = "auris-motor"
type = "stepper"
controller = "tmc2209"
controller_version = "0.1.0-preview.1"
bind = { step = 18, direction = 19, enable = 21, fault = 32, uart = "uart1" }
```

```rust
board.drive.set_step_rate(100)?;
board.drive.move_steps(200)?;
```

Optional `enable` is active low. The optional `fault` input is active high (DIAG). A DIAG fault alone does not identify the cause. Omit `uart` for standalone STEP/DIR. With UART, provide a board interface that bridges separate TX and RX signals to the chip's bidirectional single-wire input.

## UART register access

Use the generated `board.drive_uart` with an `embedded_io` transport, a bounded timeout and an `embedded_hal::delay::DelayNs` implementation. Set the address from MS1/MS2. Enable echo checking only when RX hears TX. This example assumes an address of zero and echo enabled.

```rust
use auris_drivers::controller_tmc2209::{Current, Uart};
let port = board.drive_uart.in_thread(&cx, timeout);
let mut uart = Uart::new(port, 0, 115200, true, delay)?;
uart.configure(16, Current { hold, run, delay: hold_delay })?;
let readings = uart.diagnostics()?;
```

Configure with outputs disabled. `hold` and `run` use current scale codes 0 to 31 and `hold_delay` uses 0 to 15. These are register values. Derive them from the motor and the board's current reference. A zero scale still allows current. Subdivision must be a power of two from 1 to 256. `stall_guard` configures SGTHRS and TCOOLTHRS. Evaluate the sampled load only in the calibrated StealthChop velocity range. `diagnostics` reports current scale, thermal flags, short circuit, open load, standstill and SG_RESULT.

The protocol verifies frame integrity and the IFCNT counter after writes. A failed exchange may leave partial configuration. Keep motion disabled, restore a clean transport and reapply the complete configuration before enabling the drive. `in_thread` limits each transport operation. It does not impose one deadline on the complete sequence.

See the [TMC2209 data sheet, sections 4 and 5](https://www.analog.com/media/en/technical-documentation/data-sheets/TMC2209_datasheet_rev1.09.pdf).

A step is one rising edge. Actual timing depends on the scheduler and load. Check direction setup, pulse width and maximum rate against the controller. Without an enable pin, stopping pulses may leave the windings energized.

In background mode a successful command enters the queue. Inspect `status()?.last_error` and `status()?.fault` for the execution result. In manual mode call `board.update_drive(&cx)?` regularly. Missing updates can delay shutdown.

## Verification

Software preview with simulated signals. Physical controller behavior remains unverified.
Use an appropriate power stage and independent protection. The example uses logic outputs only.
This driver needs no heap. The 768-byte stack allowance and 16-byte UART buffer declaration are provisional.
Check the firmware build report for actual resource consumption.
