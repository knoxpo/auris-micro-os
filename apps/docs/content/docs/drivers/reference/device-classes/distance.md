---
description: Measuring how far away something is, with its unit and its limits.
branch: main
code:
  - crates/device/src/distance/v1.rs
---

# Distance sensors

[A temperature or a distance](../../device-classes.md#a-temperature-or-a-distance) shows one in use. This is the kind of device. The sensor of the board module itself is [`DistanceSensor`](../devices/distance.md).

::api crates/device/src/distance/v1.rs DistanceSensor as distance::v1::DistanceSensor
- distance_limits.returns: The range, and how long a value takes.
- measure_distance.returns: The distance with its time and quality, or why there is no value.

::api crates/device/src/distance/v1.rs Distance as distance::v1::Distance

::api crates/device/src/distance/v1.rs DistanceLimits as distance::v1::DistanceLimits
- new.step_millimeters: The smallest step.
- new.least: The nearest distance.
- new.most: The farthest distance.
- new.usual_ms: How long one value takes, in milliseconds.
