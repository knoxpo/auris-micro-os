---
description: Lights and sensors without hardware, for the tests of a program.
branch: main
code:
  - crates/device/src/simulated.rs
---

# Pretended devices

These need the feature `simulated` of `auris-device`. A test on your computer gives them to the function that takes any light or any sensor.

```toml
[dev-dependencies]
auris-device = { path = "../auris-micro-os/crates/device", features = ["simulated"] }
```

::api crates/device/src/simulated.rs SimulatedLight as simulated::SimulatedLight
- new: Dark, and it works.
- fail.error: What each call returns from now on, or `None` to work again.
- shows.returns: The colour that somebody would see.

::api crates/device/src/simulated.rs SimulatedLights as simulated::SimulatedLights
- new: All off, and it works.
- fail.error: What each call returns from now on, or `None` to work again.
- shows.returns: One value for each light.

::api crates/device/src/simulated.rs SimulatedLightSensor as simulated::SimulatedLightSensor
- new.answers: What it says, one after the other.
- sees.light: How much light there is from now on.
- fail.error: What each call returns from now on, or `None` to work again.

::api crates/device/src/simulated.rs LightAnswer as simulated::LightAnswer

::api crates/device/src/simulated.rs SimulatedClimateSensor as simulated::SimulatedClimateSensor
- new.answers: What it says, one after the other.
- feels.temperature: How warm it is from now on.
- feels.humidity: How humid it is from now on.
- fail.error: What each call returns from now on, or `None` to work again.

::api crates/device/src/simulated.rs ClimateAnswer as simulated::ClimateAnswer

::api crates/device/src/simulated.rs SimulatedDistanceSensor as simulated::SimulatedDistanceSensor
- new.answers: What it says, one after the other.
- sees.distance: How far away something is from now on, or `None` if nothing is there.
- fail.error: What each call returns from now on, or `None` to work again.

::api crates/device/src/simulated.rs DistanceAnswer as simulated::DistanceAnswer
