---
description: Measuring light once or again and again, with its unit and its limits.
branch: main
code:
  - crates/device/src/light_sensor/v1.rs
---

# Light sensors

[A light sensor](../../device-classes.md#a-light-sensor) shows these in use.

::api crates/device/src/light_sensor/v1.rs LightSensor as light_sensor::v1::LightSensor
- light_limits.returns: The range, and how long a value takes.
- measure_light.returns: The light with its time and quality, or why there is no value.

::api crates/device/src/light_sensor/v1.rs ContinuousLight as light_sensor::v1::ContinuousLight
- start_light.returns: `Ok` once the sensor measures.
- next_light.returns: As for `measure_light`.
- stop_light: Ends the continuous measurement.
- stop_light.returns: `Ok` once the sensor has stopped.

::api crates/device/src/light_sensor/v1.rs Illuminance as light_sensor::v1::Illuminance

::api crates/device/src/light_sensor/v1.rs LightLimits as light_sensor::v1::LightLimits
- new.finest: The smallest step.
- new.most: The end of the range.
- new.usual_ms: How long one value takes, in milliseconds.
