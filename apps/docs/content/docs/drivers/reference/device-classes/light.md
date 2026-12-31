---
description: One light, a brightness, a colour, and strips and banks of lights.
branch: main
code:
  - crates/device/src/light/v1.rs
---

# Lights

[A program for any light](../../device-classes.md) shows these in use. Each trait is one kind that a board file can ask for:

| In the board file | Trait | For |
|---|---|---|
| `light.v1` | `Light` | On and off |
| `light.dim.v1` | `Dim` | A brightness |
| `light.color.v1` | `Color` | A colour |
| `light.strip.v1` | `Lights` with `Rgb` | Many lights with colours |
| `light.bank.v1` | `Lights` with `Brightness` | Many lights without |

::api crates/device/src/light/v1.rs Light as light::v1::Light
- turn.on: `true` for on, `false` for off.
- turn.returns: `Ok` once the light has accepted it.
- is_on.returns: `None` if nobody knows.

::api crates/device/src/light/v1.rs Dim as light::v1::Dim
- set_brightness: Sets how bright the light is when it is on.
- set_brightness.to: From `Brightness(0)` to `Brightness::FULL`.
- set_brightness.returns: `Ok` once it is accepted or kept.

::api crates/device/src/light/v1.rs Color as light::v1::Color
- set_color: Sets the colour that the light has when it is on.
- set_color.to: The colour. The brightness stays.
- set_color.returns: `Ok` once it is accepted or kept.

::api crates/device/src/light/v1.rs Lights as light::v1::Lights
- count: How many lights there are.
- write.first: The number of the first light to change, from 0.
- write.values: One for each light from there on.
- write.returns: `Unsupported` if there are not so many lights.
- fill.value: What each of them shows then.
- fill.returns: `Ok` once all have accepted it.

::api crates/device/src/light/v1.rs Brightness as light::v1::Brightness
- FULL: All the light there is.
- percent.percent: From 0 to 100.
- step_of.steps: What `brightness_steps` of the driver says.
- of_color.color: Red, green or blue of an `Rgb`.

::api crates/device/src/light/v1.rs Rgb as light::v1::Rgb
- BLACK: No light.
- WHITE: All of each colour.
- Rgb.red: From 0 to 255.
- Rgb.green: From 0 to 255.
- Rgb.blue: From 0 to 255.
- new: Red, green and blue.
- new.red: From 0 to 255.
- new.green: From 0 to 255.
- new.blue: From 0 to 255.

::api crates/device/src/light/v1.rs AsOne as light::v1::AsOne
- new: Makes one light of them.
- new.lights: The strip or the bank.
