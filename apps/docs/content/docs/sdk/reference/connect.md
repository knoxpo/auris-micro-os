---
description: The types and calls of auris::connect, with the feature connect.
branch: main
code: [crates/connect/src/lib.rs, crates/connect/src/desk.rs, crates/connect/src/door.rs, crates/connect/src/shared.rs, crates/pairing/src/code.rs, crates/pairing/src/label.rs, crates/pairing/src/lib.rs]
---

# Connect

These names are in the module `auris::connect`, with the feature `connect` of the package `auris`. That brings the feature `bluetooth` too. [Pairing with the code on the label](../../connect/pairing.md) shows how they work together, and [messages between a device and an app](../../../../../../docs/connect-messages.md) how a product makes its own messages.

**No outside expert has reviewed the pairing and the sealing behind these names.** They ran on the ESP32 only with a simulated phone and without the radio.

`auris::connect::protocol` is the package `auris-protocol`: `Request`, `Reason`, `Role`, `State`, `Leases` and the other parts of the messages.

## In the thread of Bluetooth

::api-inside crates/connect/src/lib.rs Connect

::api-inside crates/connect/src/lib.rs Session

::api-inside crates/connect/src/lib.rs Next

::api-inside crates/connect/src/lib.rs Asked

::api-inside crates/connect/src/lib.rs Ended

::api-inside crates/connect/src/lib.rs Stage

::api-inside crates/connect/src/desk.rs Desk
- new: An empty desk, for a `static`.

::api-inside crates/connect/src/shared.rs Shared

## In the thread of the door

::api-inside crates/connect/src/door.rs Door

::api-inside crates/connect/src/door.rs News

::api-inside crates/pairing/src/code.rs CodeRecord

::api-inside crates/pairing/src/label.rs DeviceId
- bytes: The 16 bytes, as they go into the answer to `GetDevice`.

::api-inside crates/pairing/src/factory.rs read_factory_data

::api-inside crates/pairing/src/lib.rs Refusal
- Refusal: Why the door said no to a phone.
