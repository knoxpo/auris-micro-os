# Go or no-go

Roadmap item 0.6. Does Bluetooth with pairing leave enough room on the ESP32?

**Decision: go.** Decided by Nayan on 26 December 2026.

## The numbers

| | At `s` | At `z` |
|---|---|---|
| Espressif's Bluetooth example with pairing | 455.6 KiB | 462.4 KiB |
| Room below the 504 KiB limit | 48.4 KiB | 41.6 KiB |
| With bonds kept in flash as well (built, never run) | 486.0 KiB | 487.1 KiB |

| Rule from the plan | Decision |
|---|---|
| Up to 504 KiB | **Go** |
| 504 to 568 KiB | Go, with a plan for the difference |
| Over 568 KiB | Stop |

Both levels are in the first row. Settings, memory and method are in
[the full result](../benchmarks/radio-size-a2a81739bc1e.txt).

## What the numbers did not show then

- **The size of Auris.** Everything around the radio library in this test is Espressif's code.
  Our own replacement is not written yet, so its size is unknown until M2.
- **A phone.** Both images start and advertise on the ESP32. Nobody has connected or paired
  with a phone yet.
- **Memory during a connection.** The heap peaked at 15.5 KiB while advertising. Use during a
  connection and pairing is not measured.

## Measured since then

On 27 December 2026, in M2:

- **Our own size.** The `bluetooth` example, with our radio driver and pairing, takes 390.9 KiB. That is
  113.1 KiB below the limit, in [the comparison](../benchmarks/bluetooth-fa7c9ffdc383.txt). So the decision stays.
- **A phone.** An iPhone paired with the program from this test, and with our own. With ours it stayed
  connected for [an hour](../benchmarks/bluetooth-hour-iphone-227fd1c.txt).
- **Memory.** With the iPhone, the heap reached 15,884 bytes in the program from this test, and 11,328 in
  ours. The two programs differ, so this is a rough comparison.

## What to watch

- Pairing and its cryptography cost about 113 KiB. The plan allows 40 KiB for cryptography.
  Bluetooth without pairing is smaller than planned, so the total still fits, but the two
  budgets in the plan need new numbers.
- `s` is smaller than `z` here, so `s` stays the default.
- If a program like this one goes over 504 KiB later, the rule above applies again.
