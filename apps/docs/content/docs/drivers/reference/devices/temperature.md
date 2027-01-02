---
description: The temperature sensor DS18B20, alone or one of several on its bus.
branch: main
code:
  - tools/board/src/drivers.rs
  - crates/auris/src/wiring/one_wire.rs
  - drivers/ds18b20/src/lib.rs
---

# Temperature

The sensor DS18B20 on a 1-Wire bus. [A temperature](../../../sdk/devices.md#a-temperature) shows it in use. **No real part was tried yet.**

To install, connect and configure it, see the page of [the DS18B20](../../catalog/ds18b20.md).

::api crates/auris/src/wiring/one_wire.rs TemperatureSensor
- in_thread.cx: The context of this thread, which sleeps while the sensor measures.
- in_thread.returns: The sensor, for a function that takes any [`temperature::v1::TemperatureSensor`](../device-classes/climate.md).
- measure.cx: The context of this thread, which sleeps meanwhile.
- measure.returns: The temperature and when it was measured, or why there is none.
- measure_at.cx: The context of this thread, which sleeps meanwhile.
- measure_at.address: That of the sensor. [`OneWireSearch`](one-wire.md) finds it.
- measure_at.returns: As for `measure`.

```rust
fn water(cx: &ThreadCx, sensor: &mut TemperatureSensor) {
    match sensor.measure(cx) {
        Ok(reading) => println!("{} thousandths of a degree", reading.value.millicelsius),
        Err(error) => println!("no temperature: {error:?}"),
    }
}
```

::api drivers/ds18b20/src/lib.rs Temperature

::api drivers/ds18b20/src/lib.rs Error as TemperatureError
