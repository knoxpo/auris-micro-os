---
description: Every call for deep sleep and wake locks, the reasons to wake and to stay awake, and data that is kept.
branch: phase/5-packages-and-power
code: [crates/auris/src/sleep/mod.rs, crates/auris/src/sleep/device.rs, crates/sleep/src/place.rs, ports/esp32/start/src/sleep.rs]
---

# Sleep

These are in `auris::sleep`. They exist in a program for the ESP32 when `auris.toml` has `[services.sleep]`. If you build with Cargo alone, turn on the feature `sleep` of the `auris` package. For light sleep, that is the feature `light-sleep`, which brings `sleep` too. [Light sleep](../light-sleep.md) and [Deep sleep](../sleep.md) show how to use them.

Light sleep itself needs no call.

::api crates/auris/src/sleep/device.rs stay_awake

::api crates/auris/src/sleep/device.rs Awake

::api crates/auris/src/sleep/device.rs now

::api crates/auris/src/sleep/device.rs deep

::api crates/auris/src/sleep/device.rs off

::api crates/auris/src/sleep/device.rs wake_in

::api crates/auris/src/sleep/device.rs woken

::api ports/esp32/start/src/sleep.rs missed

::api crates/auris/src/sleep/device.rs Wake

::api crates/auris/src/sleep/device.rs Buttons
- has: Whether it is one of them. A button without `wake = true` never is.

::api crates/auris/src/sleep/device.rs StaysAwake

::api crates/auris/src/sleep/mod.rs Kept
- new: Only for a static with `#[auris::kept]`.

::api crates/auris/src/lib.rs kept

::api crates/sleep/src/place.rs Keep

`#[derive(Kept)]`, or `#[derive(auris::sleep::Kept)]` without a `use`, implements it for a struct. The struct needs `Clone` and `Copy` too. Each field has to be something that can be kept. An enum cannot be: keep a number for it.
