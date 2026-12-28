---
description: The package between a Bluetooth host and the radio driver of a chip, and what it adds.
branch: phase/6-connect
code:
  - crates/bluetooth/src/lib.rs
  - crates/auris/tests/hosts/mod.rs
  - crates/auris/tests/hosts/faults.rs
  - crates/auris/tests/hosts/layout.rs
  - ports/esp32/radio/src/link.rs
  - Cargo.toml
---

# The Bluetooth host

Bluetooth has two halves. The **controller** sends and receives, and is part of the chip. The **host** above it knows services, pairing and encryption keys.

Auris did not write a host. It uses [TrouBLE](https://github.com/embassy-rs/trouble), the package `trouble-host` 0.7.0, for Bluetooth LE. The package `auris-bluetooth` connects it to a radio driver, and knows no chip.

Programs do not name any of these packages. They use [`auris::bluetooth`](device.md), which is built on them.

## What it adds

`Hci` passes packets between the two halves, and does four things that the host leaves out:

| | Why |
|---|---|
| **A limit for incoming data** | The controller may send at most 8 packets that the host has not read. So a slow host cannot fill the memory. The other device has to wait instead |
| **Safe random numbers** | The host asks for them to make its keys. They come from [`random::fill`](random-numbers.md), which fails rather than give a number that somebody could work out |
| **A time for pairing** | The host cannot refuse to pair. So a request outside the time that the program allows is made unreadable on its way, and the host answers the phone that it does not know such a request |
| **A check of messages about values** | The host panics on one that is too short, and on a search for groups by a long UUID. So any phone near could restart the device. Such a message is dropped, and the phone gets no answer. A device also drops answers that it never asked for. The host would keep them until no memory for packets is left. A limit for the length of messages below 23 bytes, the least in Bluetooth, becomes 23 |

## What a chip has to bring

A radio driver implements the trait `Link`:

```rust
pub trait Link {
    /// How many connections the controller can hold at once.
    const CONNECTIONS: usize;
    type Packet: Deref<Target = [u8]>;

    fn poll_receive(&self, cx: &mut Context) -> Poll<Self::Packet>;
    fn poll_send(&self, cx: &mut Context, packet: &[u8]) -> Poll<Result<(), Refused>>;
    fn fill_random(&self, bytes: &mut [u8]) -> Result<(), Refused>;
}
```

The [driver of the ESP32](radio-copy.md) does. It is the only one so far.

## Pairing

The host pairs with LE Secure Connections. The older way of pairing is switched off. A program can choose [when a phone may pair](device.md#who-may-pair) and [keep its keys](device.md#let-a-phone-come-back), but nothing proves who the phone is.

## What was tested

- **Without a radio**, a device and two phones, all with the real host, connect and exchange data through this package, on the computer and in the emulator. One phone pairs, and is refused before the time for it. 100 packets for a host that reads nothing for a while all arrive in order, and never more than 8 wait. On the computer, a phone also sends every kind of message about values in many lengths, guesses a value that it may not read, and comes back too early. A phone that remembers the layout of one device also meets a second one with [another layout](device.md#when-you-change-the-values), and notices.
- **The emulator needs a change for the test.** With this version, the test ends there only if it never sets an alarm in the past, because the emulator loses such an alarm. That change is not in the repository. [The result](https://github.com/knoxpo/auris-micro-os/blob/main/benchmarks/bluetooth-layout-6fe5c7dd6c69.txt)
- **The stack** that a device needs to pair is measured in the emulator by the example `pairing-stack`. `scripts/check.sh` also calculates it for two finished programs, and fails if [it is too much](device.md#what-it-needs).
- **On the ESP32**, the host resets the controller and reads its version, which is Bluetooth 4.2. An iPhone and a Mac have connected and paired. [The numbers](measured.md)
