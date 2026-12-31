---
description: How long a pin is high and low, measured by the hardware.
branch: main
code:
  - tools/board/src/drivers.rs
  - crates/auris/src/wiring/pulse.rs
  - ports/esp32/chip/src/pulse.rs
---

# Pulse input

For a remote control, a fan or an ultrasonic sensor. [Pulses](../../../sdk/devices.md#pulses) shows it in use.

To install, connect and configure it, see the page of [the pulse input](../../catalog/pulse-input.md).

::api crates/auris/src/wiring/pulse.rs PulseInput
- capture.cx: The context of this thread, which sleeps meanwhile.
- capture.buffer: Room for the levels. A signal with more of them is `PulseError::TooLong`.
- capture.deadline: When to give up.
- capture.returns: The part of `buffer` that was filled.
- measure.cx: The context of this thread, which sleeps meanwhile.
- measure.deadline: When to give up.
- measure.returns: The average of the periods.

```rust
fn fan(cx: &ThreadCx, input: &mut PulseInput) {
    match input.measure(cx, Deadline::at(cx.now() + Duration::from_millis(500))) {
        Ok(wave) => println!("{} Hz", wave.millihertz() / 1000),
        Err(error) => println!("no signal: {error:?}"),
    }
}
```

::api ports/esp32/chip/src/pulse.rs Pulse

::api ports/esp32/chip/src/pulse.rs Wave

::api ports/esp32/chip/src/pulse.rs Error as PulseError
