---
description: The log with every macro, level and call.
branch: phase/5-packages-and-power
code: [crates/auris/src/log.rs, crates/log/src/lib.rs, ports/esp32/start/src/log.rs]
---

# Log reference

These are in the module `auris::log`, with the feature `log` of `auris`. [The log](../log.md) shows how to use it.

## Messages

The four macros take a text and its values. They never wait.

```rust
log::error!("the bus stands still, state {:#x}", state);
log::warn!("tank {} is at {} C", tank, degrees);
log::info!("the pump starts");
log::debug!("{volts:.2} V");
```

::api crates/auris/src/log.rs error

::api crates/auris/src/log.rs warn

::api crates/auris/src/log.rs info

::api crates/auris/src/log.rs debug

::api crates/log/src/value.rs Loggable

::api crates/log/src/lib.rs Level

## Sending them

These two and `STACK` exist only in a program for the ESP32.

::api ports/esp32/start/src/log.rs over_cable

::api ports/esp32/start/src/log.rs set_level

::api ports/esp32/start/src/log.rs STACK
