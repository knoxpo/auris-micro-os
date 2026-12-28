---
description: The package between a Bluetooth host and the radio driver of a chip, and what it adds.
branch: main
code:
  - crates/bluetooth/src/lib.rs
  - crates/bluetooth/tests/two_hosts/mod.rs
  - ports/esp32/radio/src/link.rs
  - Cargo.toml
---

# The Bluetooth host

Bluetooth has two halves. The **controller** sends and receives, and is part of the chip. The **host** above it knows services, pairing and encryption keys.

Auris did not write a host. It uses [TrouBLE](https://github.com/embassy-rs/trouble), the package `trouble-host` 0.7.0, for Bluetooth LE. The package `auris-bluetooth` connects it to a radio driver, and knows no chip.

**Programs with only the `auris` package cannot use it yet.** The [`bluetooth` example](first-connection.md) names the packages itself.

## What it adds

`Hci` passes packets between the two halves, and does two things that the host leaves out:

| | Why |
|---|---|
| **A limit for incoming data** | The controller may send at most 8 packets that the host has not read. So a slow host cannot fill the memory. The other device has to wait instead |
| **Safe random numbers** | The host asks for them to make its keys. They come from [`random::fill`](random-numbers.md), which fails rather than give a number that somebody could work out |

## What a chip has to bring

A radio driver implements the trait `Link`:

```rust
pub trait Link {
    type Packet: Deref<Target = [u8]>;

    fn poll_receive(&self, cx: &mut Context) -> Poll<Self::Packet>;
    fn poll_send(&self, cx: &mut Context, packet: &[u8]) -> Poll<Result<(), Refused>>;
    fn fill_random(&self, bytes: &mut [u8]) -> Result<(), Refused>;
}
```

The [driver of the ESP32](radio-copy.md) does. It is the only one so far.

## Pairing

The example pairs with LE Secure Connections. The older way of pairing is switched off. Keys are not stored, and there is no code yet that decides who may pair.

## What was tested

- **Without a radio**, two of the real hosts connect, pair and exchange data through this package, on the computer and in the emulator. 100 packets for a host that reads nothing for a while all arrive in order, and never more than 8 wait.
- **On the ESP32**, the host resets the controller and reads its version, which is Bluetooth 4.2. An iPhone and a Mac have connected and paired. [The numbers](measured.md)
