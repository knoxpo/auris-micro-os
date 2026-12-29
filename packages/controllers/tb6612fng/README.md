# auris-tb6612fng

Speed, direction, standby and braking for one TB6612FNG channel. This driver implements `actuator.bridge.v1` for the Auris SDK.

## Example

Add the device to the board file selected in `auris.toml` and run `auris build`. GPIO numbers are illustrative.

```toml
[devices.drive]
driver = "auris-motor"
type = "brushed"
controller = "tb6612fng"
controller_version = "0.1.0-preview.1"
bind = { in1 = 18, in2 = 19, enable = 21, standby = 22 }
```

```rust
board.drive.set_speed(35)?;
board.drive.start()?;
```

One channel uses two direction inputs, PWM on `enable` and optional STBY on `standby`. If STBY controls multiple channels, do not assign it to one channel. Optional `fault` needs an external active-low source. The chip has no dedicated fault output. Default duty is zero and `frequency_hz` defaults to 20000.

`reverse()` removes PWM before changing direction. `brake()` sets both inputs high. With no standby pin, `stop()` sets both inputs low and PWM high to request high impedance. PWM low alone selects short braking.

See the [Toshiba TB6612FNG data sheet, control table](https://toshiba.semicon-storage.com/info/docget.jsp?did=10660&prodName=TB6612FNG).

In background mode a successful command enters the queue. Inspect `status()?.last_error` and `status()?.fault` for the execution result. In manual mode call `board.update_drive(&cx)?` regularly. Missing updates can delay shutdown.

## Verification

Software preview with simulated signals. Physical controller behavior remains unverified.
Use an appropriate power stage and independent protection. The example uses logic outputs only.
This driver needs no heap. The 256-byte stack allowance is provisional.
Check the firmware build report for actual resource consumption.
