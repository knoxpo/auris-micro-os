---
description: The decorators, types and calls of auris::bluetooth, with the feature bluetooth.
branch: phase/6-connect
code: [crates/auris/src/bluetooth.rs, crates/bluetooth-device/src/lib.rs, crates/bluetooth-device/src/key.rs, crates/macros/src/bluetooth.rs]
---

# Bluetooth

These names are in the module `auris::bluetooth`, with the feature `bluetooth` of the package `auris`. That brings the feature `async` too. [Bluetooth in your program](../../connect/device.md) has a whole program and explains who may pair.

## The decorators

| Above | Write | Settings |
|---|---|---|
| A struct of services | `#[bluetooth::device(...)]` | `name`, 1 to 29 bytes. `connections`, how many phones at once, or 1 without it. `remember`, without a value, to [let phones come back](../../connect/device.md#let-a-phone-come-back) |
| A struct of values | `#[bluetooth::service(...)]` | `uuid` |
| A field of a service | `#[value(...)]` | See below |

| Setting of a value | A phone can |
|---|---|
| `read` | Read it |
| `write` | Write it, and gets an answer |
| `write_without_response` | Write it without an answer, which is faster |
| `notify` | Subscribe, and then hears each new value from `Phone::notify` |

- `uuid` always has to be there: a text such as `"6b2f0010-7f0a-4c39-9d3c-1f6a3d1c5e20"`, or a short number such as `0x180F` for one from the Bluetooth standard.
- A device has at most 9 values with `notify`. More do not compile.
- `paired` allows all of that only to a phone that has paired.
- `initial = 7` is the first value. Without it, that is the default of the type.
- The type is a number, `bool`, `[u8; N]`, or a `Vec<u8, N>` or `String<N>` of the package `heapless`. Numbers go out with the lowest byte first.

The device gets a function `run`. `Lamp::run(bluetooth, serve).await` runs the async function `serve` with the device. It ends when `serve` returns, or with an error when the radio fails.

## Starting the radio

`bluetooth::start(&cx)` starts it once and returns a `Bluetooth`, or a `StartError`. It blocks, so it belongs in a plain main, before the tasks run. `bluetooth::heap_use()` says how full the memory of the radio is. `bluetooth::longest_pause()` gives the longest time without an interrupt of the radio since the last call. It helps to find out [why a connection was lost](../../../../../../docs/lost-connections.md).

::api-inside crates/bluetooth-device/src/lib.rs Device

::api-inside crates/bluetooth-device/src/lib.rs Phone

::api-inside crates/bluetooth-device/src/lib.rs Event

::api-inside crates/bluetooth-device/src/lib.rs Timing

::api-inside crates/bluetooth-device/src/key.rs Key

::api-inside crates/bluetooth-device/src/key.rs NoKey

::api-inside crates/bluetooth-device/src/lib.rs Write

::api-inside crates/bluetooth-device/src/lib.rs Value

::api-inside crates/bluetooth-device/src/lib.rs Reason

::api-inside crates/bluetooth-device/src/lib.rs Error
