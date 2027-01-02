---
description: The distance sensor VL53L0X, with each value and each reason for none.
branch: main
code:
  - tools/board/src/drivers.rs
  - crates/auris/src/wiring.rs
  - drivers/vl53l0x/src/lib.rs
---

# Distance

The sensor VL53L0X on an I2C bus. [A distance](../../../sdk/devices.md#a-distance) shows it in use. **No real part was tried yet.**

To install, connect and configure it, see the page of [the VL53L0X](../../catalog/vl53l0x.md).

::api crates/auris/src/wiring.rs DistanceSensor
- in_thread.cx: The context of this thread, which sleeps while the sensor measures.
- in_thread.returns: The sensor, for a function that takes any [`distance::v1::DistanceSensor`](../device-classes/distance.md).
- measure.cx: The context of this thread, which sleeps meanwhile.
- measure.returns: The distance and when it was measured, or why there is none.

```rust
fn look(cx: &ThreadCx, sensor: &mut DistanceSensor) {
    match sensor.measure(cx) {
        Ok(reading) => println!("{} mm", reading.value.millimeters),
        Err(error) => println!("no distance: {error:?}"),
    }
}
```

::api drivers/vl53l0x/src/lib.rs Distance
- Distance: What the sensor measured.
- Distance.millimeters: From the sensor to what is in front of it.

::api crates/auris/src/wiring.rs DistanceError
- DistanceError: [A distance](../../../sdk/devices.md#a-distance) lists all of them. If the sensor measured and got no distance, the error has a `NoDistance` with the reason.

::api drivers/vl53l0x/src/lib.rs Reason as NoDistance
- Reason: Why the sensor measured and got no distance.
- Reason.TooClose: Something is nearer than the sensor can measure.
- Reason.TooFar: It is farther away than the sensor can measure.
