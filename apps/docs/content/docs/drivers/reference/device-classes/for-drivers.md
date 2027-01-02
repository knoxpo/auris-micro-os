---
description: The clock and the bus that a driver gets, and the helpers for its author.
branch: main
code:
  - crates/device/src/lib.rs
  - crates/device/src/light/v1.rs
  - crates/device/src/bit_output.rs
  - crates/auris/src/wiring/bits.rs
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

## An output for bits

For a part that takes long and short pulses on one wire, such as a [strip of LEDs](../../catalog/ws2812.md). In the `Cargo.toml` of a driver, its type is `"bit-output"`. The ESP32 has one, which makes pulses in steps of 312.5 ns, four for each bit.

::api crates/device/src/bit_output.rs BitOutput as bit_output::BitOutput
- send_bits.bytes: What to send. It has to be in RAM.
- send_bits.format: What the part understands.
- send_bits.returns: `Ok` once the part has had time to show it.

::api crates/device/src/bit_output.rs BitFormat as bit_output::BitFormat
- BitFormat.zero: The times of a 0.
- BitFormat.one: The times of a 1.

::api crates/device/src/bit_output.rs BitShape as bit_output::BitShape
- BitShape.high_ns: How long the line is high.
- BitShape.low_ns: How long it is low after that.

## What the board module gives to a driver from a package

These are in `auris::wiring`. `ThreadClock` is also a delay for [any crate that wants one](../../use-a-driver.md#a-crate-that-does-not-know-auris).

::api crates/auris/src/wiring/outside.rs ThreadClock
- new: For the thread that has this `cx`.
- new.cx: The context of this thread, which sleeps while the driver waits.

::api crates/auris/src/wiring/outside.rs TaskClock

::api crates/auris/src/wiring/outside.rs TaskBus

::api crates/auris/src/wiring/bits.rs BitPulses
- in_thread.cx: The context of this thread, which sleeps while the hardware sends.

::api crates/auris/src/wiring/bits.rs TaskBits

::api ports/esp32/kernel/src/bits.rs ThreadBits
