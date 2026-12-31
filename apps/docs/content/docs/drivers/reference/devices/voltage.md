---
description: A voltage on a pin, also behind two resistors.
branch: main
code:
  - tools/board/src/drivers.rs
  - crates/auris/src/wiring.rs
  - drivers/adc-voltage/src/lib.rs
  - ports/esp32/kernel/src/adc.rs
---

# Voltage

A pin of the ADC, such as for a battery. [A voltage](../../../sdk/devices.md#a-voltage) shows it in use, and [Board files](../../../boards/board-files.md#a-voltage) says how to calibrate it. **The pin must never get more than 3.3 V.**

To install, connect and configure it, see the page of [the voltage](../../catalog/adc-voltage.md).

::api crates/auris/src/wiring.rs VoltageInput
- measure.cx: The context of this thread.
- measure.returns: The voltage and when it was measured, or why there is none.

```rust
fn check(cx: &ThreadCx, battery: &mut VoltageInput) {
    match battery.measure(cx) {
        Ok(reading) => println!("{} mV", reading.value.millivolts),
        Err(error) => println!("no voltage: {error:?}"),
    }
}
```

::api drivers/adc-voltage/src/lib.rs Voltage
- Voltage: A voltage, and not how full a battery is.
- Voltage.millivolts: Before the resistors, if there are some.

::api ports/esp32/kernel/src/adc.rs AnalogError
