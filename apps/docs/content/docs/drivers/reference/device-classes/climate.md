---
description: Measuring temperature, humidity, or both at the same moment.
branch: main
code:
  - crates/device/src/temperature/v1.rs
  - crates/device/src/humidity/v1.rs
  - crates/device/src/climate/v1.rs
---

# Temperature and humidity

A sensor that measures both has three kinds: one for each value, and one for both values of the same moment. [A temperature or a distance](../../device-classes.md#a-temperature-or-a-distance) shows one in use.

## Temperature

::api crates/device/src/temperature/v1.rs TemperatureSensor as temperature::v1::TemperatureSensor
- temperature_limits.returns: The range, and how long a value takes.
- measure_temperature.returns: The temperature with its time and quality, or why there is no value.

::api crates/device/src/temperature/v1.rs Temperature as temperature::v1::Temperature

::api crates/device/src/temperature/v1.rs TemperatureLimits as temperature::v1::TemperatureLimits
- new.step_millicelsius: The smallest step.
- new.least: The cold end.
- new.most: The warm end.
- new.usual_ms: How long one value takes, in milliseconds.

## Humidity

::api crates/device/src/humidity/v1.rs HumiditySensor as humidity::v1::HumiditySensor
- humidity_limits.returns: The range, and how long a value takes.
- measure_humidity.returns: The humidity with its time and quality, or why there is no value.

::api crates/device/src/humidity/v1.rs Humidity as humidity::v1::Humidity

::api crates/device/src/humidity/v1.rs HumidityLimits as humidity::v1::HumidityLimits
- new.step_millipercent: The smallest step.
- new.least: The dry end.
- new.most: The humid end.
- new.usual_ms: How long one value takes, in milliseconds.

## Both at once

::api crates/device/src/climate/v1.rs ClimateSensor as climate::v1::ClimateSensor
- climate_limits.returns: The range, and how long a value takes.
- measure_climate.returns: Both values with its time and quality, or why there is no value.

::api crates/device/src/climate/v1.rs Climate as climate::v1::Climate

::api crates/device/src/climate/v1.rs ClimateLimits as climate::v1::ClimateLimits
- new.temperature: The limits of the temperature.
- new.humidity: The limits of the humidity.
- new.usual_ms: How long both values take, in milliseconds.
