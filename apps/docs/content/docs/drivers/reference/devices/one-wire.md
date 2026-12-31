---
description: A 1-Wire bus, its devices and their addresses.
branch: main
code:
  - tools/board/src/drivers.rs
  - crates/auris/src/wiring/one_wire.rs
  - ports/esp32/kernel/src/one_wire.rs
  - crates/one-wire/src/lib.rs
---

# 1-Wire

The board module has one of these for each 1-Wire bus of the board file. For a DS18B20, use [the driver](temperature.md).

```toml
[buses.onewire0]
type = "one-wire"
bind = { data = 4 }
pull_up_ohms = 4700
```

::api crates/auris/src/wiring/one_wire.rs OneWire
- in_thread.cx: The context of this thread, which sleeps while others have the bus.
- in_thread.returns: The bus with the trait `OneWireTrait`.

::api ports/esp32/kernel/src/one_wire.rs ThreadOneWire

::api crates/one-wire/src/lib.rs Bus as OneWireTrait
- exchange.bits: What to send. A one lets the device answer.
- exchange.count: How many bits, 1 to 8.
- exchange.returns: What the line showed.
- write.bytes: What to send.
- read.bytes: Where the answer goes.
- select.address: The device, or `None` for all of them.

::api crates/one-wire/src/lib.rs Search as OneWireSearch
- next.bus: The bus to look on. It is the same one in each call.
- next.returns: An address, `None` at the end, or why the search failed.

```rust
fn list(cx: &ThreadCx, bus: &OneWire) -> Result<(), OneWireError> {
    let mut bus = bus.in_thread(cx);
    let mut search = OneWireSearch::new();
    while let Some(address) = search.next(&mut bus)? {
        println!("{:x?}", address.bytes());
    }
    Ok(())
}
```

::api crates/one-wire/src/lib.rs Address as OneWireAddress
- new.bytes: All eight, with the checksum.
- new.returns: The address, or `Error::Checksum`.

::api crates/one-wire/src/lib.rs Error as OneWireError
