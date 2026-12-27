---
description: How much flash a Bluetooth program with pairing takes, and why the project went on.
branch: main
code:
  - docs/go-or-no-go.md
  - benchmarks/radio-size-a2a81739bc1e.txt
  - spikes/radio-size/README.md
---

# The size test

Before the work on the radio, one question had to be answered: does Bluetooth with pairing leave enough room on the ESP32?

To find out, Espressif's own Bluetooth example, with pairing added from another open example, was built and measured. That code was only for this test. It uses `esp-hal`, which an Auris image never does.

| Optimised for size, at level | `s` | `z` |
|---|---|---|
| Example with pairing | 455.6 KiB | 462.4 KiB |
| Room below the limit of 504 KiB | 48.4 KiB | 41.6 KiB |
| Pairing alone | 112.4 KiB | 114.1 KiB |

**Decision: go.** The rule was to go on up to 504 KiB. The level `s` is smaller here, so it stays the default.

## Memory

| At level `s` | Bytes |
|---|---|
| Main data RAM, with a heap of 73,728 | 104,616 of 131,072 |
| Instruction RAM | 51,224 of 131,072 |
| Heap in use while advertising, at most | 15,824 |

The controller takes another 65,536 bytes, which are not in this table.

## What the numbers do not show

- **The size of Auris with Bluetooth.** Everything around the closed libraries in this test is Espressif's code. The [example of Auris](index.md#what-the-example-has-shown) came later, with 390.9 KiB.
- **A connection.** This test only started and advertised on the ESP32. An iPhone connected and paired with the example later, on 27 December 2026.
- **Memory during a connection and pairing.** That was measured later: the heap reached 15,884 bytes.

The [decision](../../../../../docs/go-or-no-go.md) and the [full result](../../../../../benchmarks/radio-size-a2a81739bc1e.txt) have the settings and the method.
