---
description: The power service with every call, for a battery and for mains.
branch: phase/5-packages-and-power
code: [crates/auris/src/power.rs, crates/power/src/lib.rs]
---

# Power service

These are in `auris::power`. They exist in a program for the ESP32, and the [board module](../board-module.md) has them only when `auris.toml` has `[services.power]`. [Power](../power.md) shows how to use them.

::api crates/auris/src/power.rs Supply

On mains there is always enough. On a battery, `level` is the decision, and `voltage` the reading that it comes from.

::api crates/power/src/lib.rs Level
- Level: Whether a battery has enough, from the limits in `auris.toml`.

`Low` comes at once, after one reading below `low_mv`, or if the first is below `enough_mv`. `Enough` needs 10 seconds in which every reading was good. Between the two limits, the level stays as it was.

::api crates/auris/src/power.rs Battery as PowerBattery

With `source = "mains"`, `board.power` has the type `auris::power::Mains`. Its `measure` measures nothing and gives `Supply::Mains`.
