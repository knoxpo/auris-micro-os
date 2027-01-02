---
description: One test for each kind of device, for the author of a driver.
branch: main
code:
  - crates/device/src/check.rs
---

# Checks for drivers

These need the feature `simulated` of `auris-device`. A driver calls them in its tests. Each of them panics if a rule of the kind is broken, and says which one. [Create a driver](../create.md#6-test-it-without-the-part) shows one in use.

::api crates/device/src/check.rs light as check::light
- light.new: Makes a driver with a pretended part.
- light.broken: Makes the part fail with `true`, and work again with `false`.
- light.output: Says how much light comes out.

::api crates/device/src/check.rs dim as check::dim
- dim.new: Makes a driver with a pretended part.
- dim.broken: Makes the part fail with `true`, and work again with `false`.
- dim.output: Says how much light comes out.

::api crates/device/src/check.rs color as check::color
- color.new: Makes a driver with a pretended part.
- color.broken: Makes the part fail with `true`, and work again with `false`.
- color.output: Says how much red, green and blue comes out.

::api crates/device/src/check.rs lights as check::lights
- lights.new: Makes a driver with a pretended part.
- lights.broken: Makes the part fail with `true`, and work again with `false`.
- lights.output: Says how much comes out of the light with this number.

::api crates/device/src/check.rs light_sensor as check::light_sensor
- light_sensor.new: Makes a driver with a pretended part.
- light_sensor.broken: Makes the part fail with `true`, and work again with `false`.
- light_sensor.light: Sets how much light falls on the part.

::api crates/device/src/check.rs continuous_light as check::continuous_light
- continuous_light.new: Makes a driver with a pretended part.
- continuous_light.broken: Makes the part fail with `true`, and work again with `false`.
- continuous_light.light: Sets how much light falls on the part.

::api crates/device/src/check.rs temperature_sensor as check::temperature_sensor
- temperature_sensor.new: Makes a driver with a pretended part.
- temperature_sensor.broken: Makes the part fail with `true`, and work again with `false`.
- temperature_sensor.warm: Sets how warm the part is.

::api crates/device/src/check.rs humidity_sensor as check::humidity_sensor
- humidity_sensor.new: Makes a driver with a pretended part.
- humidity_sensor.broken: Makes the part fail with `true`, and work again with `false`.
- humidity_sensor.humid: Sets how humid it is at the part.

::api crates/device/src/check.rs climate_sensor as check::climate_sensor
- climate_sensor.new: Makes a driver with a pretended part.
- climate_sensor.broken: Makes the part fail with `true`, and work again with `false`.
- climate_sensor.climate: Sets both for the part.

::api crates/device/src/check.rs distance_sensor as check::distance_sensor
- distance_sensor.new: Makes a driver with a pretended part.
- distance_sensor.broken: Makes the part fail with `true`, and work again with `false`.
- distance_sensor.distance: Sets how far away something is, or `None` if nothing is there.
