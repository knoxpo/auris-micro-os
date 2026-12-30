---
description: Every call for the time of day, its sources, jumps and time zones.
branch: phase/5-packages-and-power
code: [crates/auris/src/clock/mod.rs, crates/auris/src/clock/device.rs, crates/clock/src/rules.rs, crates/clock/src/schedule.rs, crates/clock/src/utc.rs, crates/clock/src/zone.rs, ports/esp32/start/src/clock.rs]
---

# Time of day

These are in `auris::clock`. They exist in a program for the ESP32 when `auris.toml` has `[services.clock]`. If you build with Cargo alone, turn on the feature `clock` of the `auris` package. [The time of day](../clock.md) shows how to use them.

## Ask

::api crates/auris/src/clock/device.rs now as clock::now

::api crates/auris/src/clock/device.rs local as clock::local

::api crates/auris/src/clock/device.rs at as clock::at

::api crates/auris/src/clock/device.rs state as clock::state

::api crates/auris/src/clock/device.rs changed as clock::changed

::api crates/clock/src/utc.rs Utc

::api crates/clock/src/utc.rs Local

::api crates/clock/src/utc.rs Weekday

::api crates/clock/src/schedule.rs TimeOfDay
- new: A wrong time does not compile in a constant, and panics anywhere else.
- parse: Takes `06:30`, and gives `None` for anything else.
- hour: From 0 to 23.
- minute: From 0 to 59.

::api crates/auris/src/clock/mod.rs State as clock::State

::api crates/clock/src/rules.rs Jump

## Set

::api ports/esp32/start/src/clock.rs over_cable as clock::over_cable

::api ports/esp32/start/src/clock.rs STACK as clock::STACK

::api crates/auris/src/clock/device.rs offer as clock::offer

::api crates/auris/src/clock/mod.rs Reading as clock::Reading

::api crates/clock/src/rules.rs Source

::api crates/clock/src/rules.rs Change

::api crates/clock/src/rules.rs Refused

## Time zones

::api crates/auris/src/clock/device.rs zone as clock::zone

::api crates/auris/src/clock/device.rs set_zone as clock::set_zone

::api crates/clock/src/zone.rs Zone

::api crates/clock/src/zone.rs BadZone
