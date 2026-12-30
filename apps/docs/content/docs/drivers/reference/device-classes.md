---
description: Every trait, value and error of auris::device, for programs and for drivers.
branch: main
code:
  - crates/device/src/lib.rs
  - crates/device/src/light/v1.rs
  - crates/device/src/light_sensor/v1.rs
  - crates/device/src/simulated.rs
  - crates/device/src/check.rs
  - crates/auris/src/wiring/outside.rs
---

# Kinds of devices in detail

All of this is in `auris::device`, and in the package `auris-device` for a driver. [Kinds of devices](../device-classes.md) shows it in use, and says that it **was only simulated**. Version 1 of each kind can still change until real parts were tried.

**Every kind**

::api crates/device/src/lib.rs wait as device::wait

::api crates/device/src/lib.rs Error as device::Error

::api crates/device/src/lib.rs Reason as device::Reason

::api crates/device/src/lib.rs Reading as device::Reading

::api crates/device/src/lib.rs Quality as device::Quality

::api crates/device/src/lib.rs Time as device::Time

**Lights**

::api crates/device/src/light/v1.rs Light as light::v1::Light

::api crates/device/src/light/v1.rs Dim as light::v1::Dim

::api crates/device/src/light/v1.rs Color as light::v1::Color

::api crates/device/src/light/v1.rs Lights as light::v1::Lights

::api crates/device/src/light/v1.rs Brightness as light::v1::Brightness
- FULL: All the light there is.

::api crates/device/src/light/v1.rs Rgb as light::v1::Rgb
- BLACK: No light.
- WHITE: All of each colour.
- new: Red, green and blue.

::api crates/device/src/light/v1.rs AsOne as light::v1::AsOne
- new: Takes the strip or the bank.

**Light sensors**

::api crates/device/src/light_sensor/v1.rs LightSensor as light_sensor::v1::LightSensor

::api crates/device/src/light_sensor/v1.rs ContinuousLight as light_sensor::v1::ContinuousLight

::api crates/device/src/light_sensor/v1.rs Illuminance as light_sensor::v1::Illuminance

::api crates/device/src/light_sensor/v1.rs LightLimits as light_sensor::v1::LightLimits

**For drivers**

::api crates/device/src/lib.rs Clock as device::Clock

::api crates/device/src/lib.rs InThread as device::InThread

::api crates/device/src/light/v1.rs Wanted as light::v1::Wanted

::api crates/device/src/light/v1.rs LightValue as light::v1::LightValue

**What the board module gives to a driver from a package**

These are in `auris::wiring`.

::api crates/auris/src/wiring/outside.rs ThreadClock
- new: For the thread that has this `cx`.

::api crates/auris/src/wiring/outside.rs TaskClock

::api crates/auris/src/wiring/outside.rs TaskBus

**Pretended devices, with the feature `simulated`**

::api crates/device/src/simulated.rs SimulatedLight as simulated::SimulatedLight
- new: Dark, and it works.

::api crates/device/src/simulated.rs SimulatedLights as simulated::SimulatedLights
- new: All off, and it works.

::api crates/device/src/simulated.rs SimulatedLightSensor as simulated::SimulatedLightSensor

::api crates/device/src/simulated.rs LightAnswer as simulated::LightAnswer

**Tests for drivers, with the feature `simulated`**

Each of them panics if a rule is broken, and says which one. `new` makes a driver with a pretended part, `broken` makes that part fail or work again, and `output` says how much light comes out.

::api crates/device/src/check.rs light as check::light

::api crates/device/src/check.rs dim as check::dim

::api crates/device/src/check.rs color as check::color

::api crates/device/src/check.rs lights as check::lights

::api crates/device/src/check.rs light_sensor as check::light_sensor

::api crates/device/src/check.rs continuous_light as check::continuous_light
