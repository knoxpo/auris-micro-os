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
