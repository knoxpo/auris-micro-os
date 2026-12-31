---
description: The clock and the bus that a driver gets, and the helpers for its author.
branch: main
code:
  - crates/device/src/lib.rs
  - crates/device/src/light/v1.rs
  - crates/auris/src/wiring/outside.rs
---

# For drivers

[Create a driver](../../create.md) shows these in use.

::api crates/device/src/lib.rs Clock as device::Clock
- now: The time since the start of the chip.

::api crates/device/src/lib.rs InThread as device::InThread

::api crates/device/src/light/v1.rs Wanted as light::v1::Wanted
- Wanted.brightness: What `set_brightness` got last.
- Wanted.color: What `set_color` got last.
- turn.on: What `Light::turn` got.

::api crates/device/src/light/v1.rs LightValue as light::v1::LightValue
- new.color: The colour that is wanted.
- new.brightness: How bright it has to be.

## What the board module gives to a driver from a package

These are in `auris::wiring`. `ThreadClock` is also a delay for [any crate that wants one](../../use-a-driver.md#a-crate-that-does-not-know-auris).

::api crates/auris/src/wiring/outside.rs ThreadClock
- new: For the thread that has this `cx`.
- new.cx: The context of this thread, which sleeps while the driver waits.

::api crates/auris/src/wiring/outside.rs TaskClock

::api crates/auris/src/wiring/outside.rs TaskBus
